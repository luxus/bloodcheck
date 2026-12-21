//! Background worker handlers for Chat Command macros and Regex Hotkeys.

use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use bargain_platform::{
    AppSettings, ChatCommand, ClipboardBackend, ClipboardTarget, CopyTiming, HotkeyConfig,
    HyprlandHotkeyManager, ModifierKey, PlatformError, RegexHotkey, SettingsStore, UinputInjector,
    WaylandClipboard, X11Clipboard,
};
use rune::{AppHandle, OverlayHandle};

use crate::economy_worker::{placement_rect_with_size, resolve_context};
use crate::popup_view::{TOAST_HEIGHT, TOAST_WIDTH};
use crate::state::{AppState, OverlayState, PriceCheckPhase};

/// Worker body: sleeps briefly for clipboard/uinput settlement outside the UI event loop.
fn worker_sleep(duration: Duration) {
    thread::sleep(duration);
}

const CLIPBOARD_SETTLE: Duration = Duration::from_millis(20);
const CLIPBOARD_RESTORE_DELAY: Duration = Duration::from_millis(90);
const MACRO_TOAST_DURATION: Duration = Duration::from_millis(1400);

/// Worker body: executes a configured chat command (`Enter`, `Ctrl+V`, optional `Enter`) in PoE 2.
#[allow(
    clippy::too_many_arguments,
    reason = "borrows worker-local settings, injector, clipboard context, and handles directly"
)]
pub fn handle_chat_command(
    id: &str,
    held_modifiers: &[ModifierKey],
    settings: &AppSettings,
    last_whisper_sender: Option<&str>,
    injector: &mut Option<UinputInjector>,
    allow_unfocused: bool,
    poe2_log_focused: Option<bool>,
) {
    let Some(entry) = settings.chat_commands.iter().find(|cmd| cmd.id == id) else {
        eprintln!("bargain_poe2 chat command not found: {id}");
        return;
    };
    let Some(resolved) = resolve_chat_text(&entry.command, last_whisper_sender) else {
        eprintln!("bargain_poe2 chat command skipped (empty or missing @last): {id}");
        return;
    };

    let (_, target, _, focused, active_class) = resolve_context(poe2_log_focused);
    if !focused && !allow_unfocused {
        eprintln!("bargain_poe2 chat command ignored while unfocused ({active_class})");
        return;
    }

    let previous = write_clipboard_for_target(&target, &resolved, settings.restore_clipboard);
    if !ensure_injector(injector) {
        return;
    }
    worker_sleep(CLIPBOARD_SETTLE);

    if let Some(dev) = injector.as_mut()
        && let Err(err) = dev.send_chat_command(held_modifiers, entry.submit, CopyTiming::default())
    {
        eprintln!("bargain_poe2 chat command inject failed: {err}");
    }

    if let Some(prev_text) = previous {
        worker_sleep(CLIPBOARD_RESTORE_DELAY);
        restore_clipboard_for_target(&target, &prev_text);
    }
}

/// Worker body: copies a configured regex pattern and optionally pastes it (`Ctrl+V`).
#[allow(
    clippy::too_many_arguments,
    reason = "borrows worker-local settings, injector, overlay toast state, and focus context"
)]
pub fn handle_regex_hotkey(
    id: &str,
    held_modifiers: &[ModifierKey],
    settings: &AppSettings,
    injector: &mut Option<UinputInjector>,
    overlay: &OverlayHandle<OverlayState>,
    next_seq: &mut u64,
    auto_dismiss: &mut Option<(Instant, u64)>,
    allow_unfocused: bool,
    poe2_log_focused: Option<bool>,
) {
    let Some(entry) = settings.regex_hotkeys.iter().find(|rx| rx.id == id) else {
        eprintln!("bargain_poe2 regex hotkey not found: {id}");
        return;
    };
    let pattern = entry.pattern.trim();
    if pattern.is_empty() {
        return;
    }

    let (_, target, _, focused, _) = resolve_context(poe2_log_focused);
    let can_paste = entry.paste && (focused || allow_unfocused);
    let previous =
        write_clipboard_for_target(&target, pattern, can_paste && settings.restore_clipboard);

    if can_paste {
        if ensure_injector(injector) {
            worker_sleep(CLIPBOARD_SETTLE);
            if let Some(dev) = injector.as_mut()
                && let Err(err) = dev.send_paste(held_modifiers, CopyTiming::default())
            {
                eprintln!("bargain_poe2 regex paste inject failed: {err}");
            }
            if let Some(prev_text) = previous {
                worker_sleep(CLIPBOARD_RESTORE_DELAY);
                restore_clipboard_for_target(&target, &prev_text);
            }
        }
        return;
    }

    let label = if entry.label.trim().is_empty() {
        "Copied regex"
    } else {
        entry.label.trim()
    };
    show_macro_toast(overlay, next_seq, auto_dismiss, format!("Copied: {label}"));
}

/// Worker body: persists updated Chat Commands & Regex Hotkeys and reloads global binds.
pub fn handle_update_macros(
    chat_commands: Vec<ChatCommand>,
    regex_hotkeys: Vec<RegexHotkey>,
    settings: &mut AppSettings,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
    app: &AppHandle<AppState>,
) {
    let updated = AppSettings {
        chat_commands,
        regex_hotkeys,
        ..settings.clone()
    }
    .sanitized();

    if let Err(err) = SettingsStore::save_default(&updated) {
        let msg = format!("Failed to save commands/regex: {err}");
        app.update(move |state, _| {
            state.status_message = Some((msg, true));
        });
        return;
    }

    *settings = updated;
    let (live_reloaded, reload_err) = reload_hotkeys(settings, hotkey_cfg_tx, hyprland_hotkeys);

    let (status_text, is_error) = if let Some(err) = reload_err {
        (format!("Saved, but shortcut reload failed: {err}"), true)
    } else if live_reloaded {
        ("Commands & regex hotkeys saved.".to_owned(), false)
    } else {
        (
            "Commands & regex hotkeys saved (restart for portal binds).".to_owned(),
            false,
        )
    };
    app.update(move |state, _| {
        state.status_message = Some((status_text, is_error));
    });
}

fn resolve_chat_text(raw: &str, last_whisper_sender: Option<&str>) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("@last") {
        let sender = last_whisper_sender?.trim();
        if sender.is_empty() {
            return None;
        }
        return Some(trimmed.replace("@last", sender));
    }
    Some(trimmed.to_owned())
}

fn ensure_injector(injector: &mut Option<UinputInjector>) -> bool {
    if injector.is_none() {
        match UinputInjector::new() {
            Ok(dev) => *injector = Some(dev),
            Err(err) => {
                eprintln!("bargain_poe2 uinput init failed: {err}");
                return false;
            }
        }
    }
    true
}

fn write_clipboard_for_target(
    target: &ClipboardTarget,
    text: &str,
    save_previous: bool,
) -> Option<String> {
    match target {
        ClipboardTarget::HostWayland => {
            let mut clip = match WaylandClipboard::new() {
                Ok(c) => c,
                Err(err) => {
                    eprintln!("bargain_poe2 clipboard init failed: {err}");
                    return None;
                }
            };
            let prev = if save_previous {
                clip.read_text().ok().flatten()
            } else {
                None
            };
            if let Err(err) = clip.write_text(text) {
                eprintln!("bargain_poe2 clipboard write failed: {err}");
                return None;
            }
            prev
        }
        ClipboardTarget::GamescopeX11 { display } => {
            let mut clip = X11Clipboard::new(display.clone());
            let prev = if save_previous {
                clip.read_text().ok().flatten()
            } else {
                None
            };
            if let Err(err) = clip.write_text(text) {
                eprintln!("bargain_poe2 X11 clipboard write failed: {err}");
                return None;
            }
            prev
        }
    }
}

fn restore_clipboard_for_target(target: &ClipboardTarget, previous: &str) {
    match target {
        ClipboardTarget::HostWayland => {
            if let Ok(mut clip) = WaylandClipboard::new() {
                let _ = clip.write_text(previous);
            }
        }
        ClipboardTarget::GamescopeX11 { display } => {
            let mut clip = X11Clipboard::new(display.clone());
            let _ = clip.write_text(previous);
        }
    }
}

fn show_macro_toast(
    overlay: &OverlayHandle<OverlayState>,
    next_seq: &mut u64,
    auto_dismiss: &mut Option<(Instant, u64)>,
    detail: String,
) {
    *next_seq = next_seq.saturating_add(1);
    let seq = *next_seq;
    let rect = placement_rect_with_size(TOAST_WIDTH, TOAST_HEIGHT);
    overlay.set_placement(Some(rune::OverlayPlacement::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }));
    overlay.update(move |state, _| {
        state.request_seq = seq;
        state.hold_active = false;
        state.hold_pinned = false;
        state.popup_height = rect.height;
        state.phase = PriceCheckPhase::NoItem { detail };
        state.disable_outside();
    });
    overlay.show();
    *auto_dismiss = Some((Instant::now() + MACRO_TOAST_DURATION, seq));
}

#[allow(
    clippy::too_many_arguments,
    reason = "hotkey update borrows settings, optional evdev/hyprland managers, and app handle"
)]
pub fn handle_update_hotkeys(
    hotkey_hold: Option<String>,
    hotkey_locked: Option<String>,
    hotkey_settings: Option<String>,
    hotkey_item_search: Option<String>,
    hotkey_backend: String,
    settings: &mut AppSettings,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
    app: &AppHandle<AppState>,
) {
    let backend_changed = settings.hotkey_backend != hotkey_backend;
    let updated = AppSettings {
        hotkey_hold,
        hotkey_locked,
        hotkey_settings,
        hotkey_item_search,
        hotkey_backend,
        ..settings.clone()
    }
    .sanitized();

    if let Err(err) = SettingsStore::save_default(&updated) {
        let msg = format!("Failed to save shortcuts: {err}");
        app.update(move |state, _| {
            state.status_message = Some((msg, true));
        });
        return;
    }

    *settings = updated;
    let (live_reloaded, reload_err) = reload_hotkeys(settings, hotkey_cfg_tx, hyprland_hotkeys);

    let (status_text, is_error) = if let Some(err) = reload_err {
        (format!("Shortcuts saved, but reload failed: {err}"), true)
    } else if backend_changed {
        (
            "Shortcut backend saved — restart bargain_poe2 to switch backends.".to_owned(),
            false,
        )
    } else if live_reloaded {
        ("Shortcuts updated and active.".to_owned(), false)
    } else {
        (
            "Shortcuts saved — restart bargain_poe2 for portal shortcuts to update.".to_owned(),
            false,
        )
    };
    app.update(move |state, _| {
        state.status_message = Some((status_text, is_error));
    });
}

pub fn reload_hotkeys(
    settings: &AppSettings,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
) -> (bool, Option<PlatformError>) {
    if let Some(mgr) = hyprland_hotkeys {
        return match mgr.apply_settings(settings) {
            Ok(_) => (true, None),
            Err(err) => (false, Some(err)),
        };
    }
    if let Some(tx) = hotkey_cfg_tx {
        return (tx.send(HotkeyConfig::from_settings(settings)).is_ok(), None);
    }
    (false, None)
}
