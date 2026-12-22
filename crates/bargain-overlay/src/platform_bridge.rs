//! OS abstraction facade isolating Linux (`Hyprland`, `uinput`, `evdev`, Gamescope) and Windows
//! (`SendInput`, `WH_KEYBOARD_LL`, Win32 focus/DPI) details from the overlay workers and CLI.

use std::process::ExitCode;
#[cfg(target_os = "linux")]
use std::sync::mpsc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use bargain_platform::{
    AppSettings, ClipboardBackend, ClipboardTarget, CopyTiming, CursorPos, HotkeyConfig,
    ModifierKey, MonitorInfo, OverlayRect, PlatformError, SystemClipboard, copy_item_with_sentinel,
    discover_poe2_client_txt,
};
#[cfg(target_os = "linux")]
use bargain_platform::{
    CompositorKind, HyprlandClient, HyprlandHotkeyManager, UinputInjector, X11Clipboard,
    check_evdev_keyboards_readable, check_uinput_writable, detect_compositor, detect_gamescope,
    find_running_gamescope_poe2, is_poe2_window, monitor_logical_height_for, placement_for_cursor,
};
#[cfg(windows)]
use bargain_platform::{
    InputInjector, WindowsHotkeyHandle, WindowsInputInjector, cursor_pos as win_cursor_pos,
    monitors as win_monitors, query_foreground_window, spawn_windows_hotkey_listener,
    windows_monitor_logical_height_for, windows_placement_for_cursor,
};

use crate::worker::WorkerCommand;

const COPY_TIMEOUT: Duration = Duration::from_millis(450);
const COPY_POLL_INTERVAL: Duration = Duration::from_millis(12);

/// Platform-native synthetic keyboard injector (`uinput` on Linux, `SendInput` on Windows).
pub struct PlatformInjector {
    #[cfg(target_os = "linux")]
    inner: UinputInjector,
    #[cfg(windows)]
    inner: WindowsInputInjector,
}

impl PlatformInjector {
    /// Initializes the OS keyboard injector.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if the underlying device or API is unavailable.
    pub fn new() -> Result<Self, PlatformError> {
        #[cfg(target_os = "linux")]
        {
            Ok(Self {
                inner: UinputInjector::new()?,
            })
        }
        #[cfg(windows)]
        {
            Ok(Self {
                inner: WindowsInputInjector::new()?,
            })
        }
    }

    /// Emits a modifier-clean `Ctrl+Alt+C` chord for advanced item descriptions.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    pub fn send_advanced_copy(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        self.inner
            .send_advanced_copy(held_modifiers, timing, restore_modifiers)
    }

    /// Emits a modifier-clean `Ctrl+V` chord.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    pub fn send_paste(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        self.inner.send_paste(held_modifiers, timing)
    }

    /// Emits `Enter`, `Ctrl+V`, and optionally `Enter` for an in-game chat command.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    pub fn send_chat_command(
        &mut self,
        held_modifiers: &[ModifierKey],
        submit: bool,
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        self.inner.send_chat_command(held_modifiers, submit, timing)
    }
}

/// Live-reload handle for the active OS global hotkey backend.
pub struct PlatformHotkeys {
    #[cfg(target_os = "linux")]
    pub hotkey_cfg_tx: Option<Sender<HotkeyConfig>>,
    #[cfg(target_os = "linux")]
    pub hyprland_hotkeys: Option<HyprlandHotkeyManager>,
    #[cfg(windows)]
    pub windows_hook: Option<WindowsHotkeyHandle>,
}

impl PlatformHotkeys {
    /// Applies updated shortcuts from `settings` to the running hotkey backend.
    pub fn reload(&mut self, settings: &AppSettings) -> (bool, Option<PlatformError>) {
        #[cfg(target_os = "linux")]
        {
            if let Some(mgr) = self.hyprland_hotkeys.as_mut() {
                return match mgr.apply_settings(settings) {
                    Ok(_) => (true, None),
                    Err(err) => (false, Some(err)),
                };
            }
            if let Some(tx) = self.hotkey_cfg_tx.as_ref() {
                return (tx.send(HotkeyConfig::from_settings(settings)).is_ok(), None);
            }
            (false, None)
        }
        #[cfg(windows)]
        {
            if let Some(hook) = self.windows_hook.as_ref() {
                hook.update_config(HotkeyConfig::from_settings(settings));
                return (true, None);
            }
            (false, None)
        }
    }
}

#[cfg(target_os = "linux")]
pub type EvdevStart = (HotkeyConfig, mpsc::Receiver<HotkeyConfig>);

/// Startup result returned by [`setup_hotkey_backend`].
pub struct HotkeySetup {
    pub use_portal: bool,
    pub active_label: String,
    pub hotkeys: PlatformHotkeys,
    #[cfg(target_os = "linux")]
    pub evdev_start: Option<EvdevStart>,
}

#[cfg(target_os = "linux")]
fn try_setup_hyprland_hotkeys(settings: &AppSettings) -> Option<HyprlandHotkeyManager> {
    let client = HyprlandClient::from_env().ok()?;
    let exe_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(err) => {
            eprintln!("bargain_poe2 hyprland bind skipped (current_exe): {err}");
            return None;
        }
    };
    let mut mgr = match HyprlandHotkeyManager::new(client, &exe_path) {
        Ok(mgr) => mgr,
        Err(err) => {
            eprintln!("bargain_poe2 hyprland bind skipped: {err}");
            return None;
        }
    };
    match mgr.apply_settings(settings) {
        Ok(count) => {
            eprintln!("bargain_poe2 Hyprland IPC hotkeys active ({count} chord(s))");
            Some(mgr)
        }
        Err(err) => {
            eprintln!("bargain_poe2 Hyprland IPC bind failed (falling back): {err}");
            None
        }
    }
}

/// Initializes the best available global shortcut backend for the current OS.
pub fn setup_hotkey_backend(
    settings: &AppSettings,
    enable_portal: bool,
    allow_unfocused: bool,
    worker_tx: &Sender<WorkerCommand>,
) -> HotkeySetup {
    #[cfg(target_os = "linux")]
    {
        let _ = (allow_unfocused, worker_tx);
        if settings.hotkey_backend == "auto"
            && let Some(mgr) = try_setup_hyprland_hotkeys(settings)
        {
            return HotkeySetup {
                use_portal: false,
                active_label: "Active: Hyprland IPC (dynamic binds — physical & virtual keyboards)"
                    .to_owned(),
                hotkeys: PlatformHotkeys {
                    hotkey_cfg_tx: None,
                    hyprland_hotkeys: Some(mgr),
                },
                evdev_start: None,
            };
        }

        let evdev_available = check_evdev_keyboards_readable();
        let use_evdev = settings.hotkey_backend == "auto" && evdev_available;
        let use_portal = enable_portal
            && (settings.hotkey_backend == "portal"
                || (settings.hotkey_backend == "auto" && !evdev_available));

        let active_label = if use_evdev {
            "Active: evdev (direct — KDE, GNOME, Sway)".to_owned()
        } else if use_portal {
            "Active: XDG Desktop Portal (restart after changing chords)".to_owned()
        } else if settings.hotkey_backend == "manual" {
            "Active: Manual (compositor bind / CLI trigger)".to_owned()
        } else {
            "Active: Manual (no readable /dev/input keyboards; check `input` group)".to_owned()
        };

        let (cfg_tx, evdev_start) = if use_evdev {
            let (tx, rx) = mpsc::channel::<HotkeyConfig>();
            (Some(tx), Some((HotkeyConfig::from_settings(settings), rx)))
        } else {
            (None, None)
        };

        HotkeySetup {
            use_portal,
            active_label,
            hotkeys: PlatformHotkeys {
                hotkey_cfg_tx: cfg_tx,
                hyprland_hotkeys: None,
            },
            evdev_start,
        }
    }
    #[cfg(windows)]
    {
        let _ = enable_portal;
        if settings.hotkey_backend == "manual" {
            return HotkeySetup {
                use_portal: false,
                active_label: "Active: Manual (CLI / named pipe trigger)".to_owned(),
                hotkeys: PlatformHotkeys { windows_hook: None },
            };
        }
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        match spawn_windows_hotkey_listener(
            HotkeyConfig::from_settings(settings),
            allow_unfocused,
            ev_tx,
        ) {
            Ok(handle) => {
                let forward_tx = worker_tx.clone();
                std::thread::spawn(move || {
                    for event in ev_rx {
                        if !crate::worker::forward_hotkey_event(
                            event,
                            crate::worker::TriggerSource::WindowsHook,
                            &forward_tx,
                        ) {
                            break;
                        }
                    }
                });
                eprintln!("bargain_poe2 Win32 global hotkey hook active");
                HotkeySetup {
                    use_portal: false,
                    active_label: "Active: Win32 Global Hook (PoE 2 focused — live reload)"
                        .to_owned(),
                    hotkeys: PlatformHotkeys {
                        windows_hook: Some(handle),
                    },
                }
            }
            Err(err) => {
                eprintln!("bargain_poe2 Win32 hotkey hook failed: {err}");
                HotkeySetup {
                    use_portal: false,
                    active_label: format!("Unavailable: {err}"),
                    hotkeys: PlatformHotkeys { windows_hook: None },
                }
            }
        }
    }
}

/// Computes a clamped monitor-local rectangle of `(width, height)` at the current cursor.
#[must_use]
pub fn placement_rect_with_size(width: f32, height: f32) -> OverlayRect {
    let default_rect = OverlayRect {
        x: 120.0,
        y: 80.0,
        width,
        height,
    };
    #[cfg(target_os = "linux")]
    {
        let Ok(client) = HyprlandClient::from_env() else {
            return default_rect;
        };
        match (client.cursor_pos(), client.monitors()) {
            (Ok(cursor), Ok(monitors)) => placement_for_cursor(cursor, &monitors, width, height).1,
            _ => default_rect,
        }
    }
    #[cfg(windows)]
    {
        match (win_cursor_pos(), win_monitors()) {
            (Ok(cursor), Ok(monitors)) => {
                windows_placement_for_cursor(cursor, &monitors, width, height).1
            }
            _ => default_rect,
        }
    }
}

/// Returns the logical pixel height of the monitor under the cursor (or focused/first monitor).
#[must_use]
pub fn current_monitor_logical_height() -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        let client = HyprlandClient::from_env().ok()?;
        let (cursor, monitors) = (client.cursor_pos().ok()?, client.monitors().ok()?);
        monitor_logical_height_for(cursor, &monitors)
    }
    #[cfg(windows)]
    {
        let (cursor, monitors) = (win_cursor_pos().ok()?, win_monitors().ok()?);
        windows_monitor_logical_height_for(cursor, &monitors)
    }
}

/// Queries `(cursor, monitors)` on the current OS, returning `None` if unavailable.
#[must_use]
pub fn cursor_and_monitors() -> Option<(CursorPos, Vec<MonitorInfo>)> {
    #[cfg(target_os = "linux")]
    {
        let client = HyprlandClient::from_env().ok()?;
        Some((client.cursor_pos().ok()?, client.monitors().ok()?))
    }
    #[cfg(windows)]
    {
        Some((win_cursor_pos().ok()?, win_monitors().ok()?))
    }
}

/// Computes placement rectangle for a `(cursor, monitors)` snapshot on the current OS.
#[must_use]
pub fn placement_for_snapshot(
    cursor: CursorPos,
    monitors: &[MonitorInfo],
    width: f32,
    height: f32,
) -> OverlayRect {
    #[cfg(target_os = "linux")]
    {
        placement_for_cursor(cursor, monitors, width, height).1
    }
    #[cfg(windows)]
    {
        windows_placement_for_cursor(cursor, monitors, width, height).1
    }
}

/// Computes logical monitor height for a `(cursor, monitors)` snapshot on the current OS.
#[must_use]
pub fn logical_height_for_snapshot(cursor: CursorPos, monitors: &[MonitorInfo]) -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        monitor_logical_height_for(cursor, monitors)
    }
    #[cfg(windows)]
    {
        windows_monitor_logical_height_for(cursor, monitors)
    }
}

/// Resolves active window focus, clipboard target, and initial overlay rectangle.
#[must_use]
pub fn resolve_context(
    poe2_log_focused: Option<bool>,
    default_w: f32,
    default_h: f32,
) -> (String, ClipboardTarget, OverlayRect, bool, String) {
    #[cfg(target_os = "linux")]
    {
        let default_rect = OverlayRect {
            x: 120.0,
            y: 80.0,
            width: default_w,
            height: default_h,
        };
        if matches!(detect_compositor(), CompositorKind::LayerShellGeneric) {
            let focused = poe2_log_focused.unwrap_or(true);
            let active_label = if focused {
                "generic-wayland (layer-shell)"
            } else {
                "unfocused (Client.txt)"
            };
            return (
                "HostWayland (generic layer-shell)".into(),
                ClipboardTarget::HostWayland,
                default_rect,
                focused,
                active_label.into(),
            );
        }

        let Ok(client) = HyprlandClient::from_env() else {
            return (
                "HostWayland (no Hyprland IPC)".into(),
                ClipboardTarget::HostWayland,
                default_rect,
                poe2_log_focused.unwrap_or(false),
                "unknown".into(),
            );
        };

        let rect = match (client.cursor_pos(), client.monitors()) {
            (Ok(cursor), Ok(monitors)) => {
                placement_for_cursor(cursor, &monitors, default_w, default_h).1
            }
            _ => default_rect,
        };

        let Ok(Some(win)) = client.active_window() else {
            return (
                "HostWayland (no active window)".into(),
                ClipboardTarget::HostWayland,
                rect,
                false,
                "none".into(),
            );
        };

        let active_class = win.class.clone();
        if let Ok(pid) = u32::try_from(win.pid)
            && let Ok(Some(gs)) = detect_gamescope(pid)
            && let Some(display) = gs.inner_display
        {
            let focused = is_poe2_window(&win) || gs.poe2_pid.is_some();
            return (
                format!(
                    "GamescopeX11 ({display}, gs_pid={}, headless={})",
                    gs.gamescope_pid, gs.headless
                ),
                ClipboardTarget::GamescopeX11 { display },
                rect,
                focused,
                active_class,
            );
        }

        let poe2_focused = is_poe2_window(&win);
        let mode = if win.xwayland { "XWayland" } else { "Wayland" };
        (
            format!("HostWayland ({mode}, class={})", win.class),
            ClipboardTarget::HostWayland,
            rect,
            poe2_focused,
            active_class,
        )
    }

    #[cfg(windows)]
    {
        let _ = poe2_log_focused;
        let rect = placement_rect_with_size(default_w, default_h);
        let fg = query_foreground_window();
        if fg.elevated_access_denied && !fg.is_poe2 {
            return (
                "Windows (access denied — PoE 2 may be running as Administrator)".into(),
                ClipboardTarget::Windows,
                rect,
                false,
                "elevated".into(),
            );
        }
        let label = format!("Windows (proc={}, title={:?})", fg.process_name, fg.title);
        (
            label,
            ClipboardTarget::Windows,
            rect,
            fg.is_poe2,
            fg.process_name,
        )
    }
}

/// Sends `Ctrl+Alt+C` via the active OS injector and reads the copied PoE 2 item text.
///
/// # Errors
/// Returns [`PlatformError`] if keyboard injection or clipboard access fails or times out.
pub fn perform_copy(
    injector: &mut Option<PlatformInjector>,
    target: &ClipboardTarget,
    held_modifiers: &[ModifierKey],
    restore_clipboard: bool,
) -> Result<String, PlatformError> {
    if injector.is_none() {
        *injector = Some(PlatformInjector::new()?);
    }
    let Some(dev) = injector.as_mut() else {
        return Err(PlatformError::UinputIo("virtual keyboard missing".into()));
    };

    match target {
        ClipboardTarget::HostWayland | ClipboardTarget::Windows => {
            let mut clip = SystemClipboard::new()?;
            copy_item_with_sentinel(
                &mut clip,
                || dev.send_advanced_copy(held_modifiers, CopyTiming::default(), false),
                COPY_TIMEOUT,
                COPY_POLL_INTERVAL,
                restore_clipboard,
            )
            .map(|out| out.text)
        }
        ClipboardTarget::GamescopeX11 { display } => {
            #[cfg(target_os = "linux")]
            {
                let mut clip = X11Clipboard::new(display.clone());
                copy_item_with_sentinel(
                    &mut clip,
                    || dev.send_advanced_copy(held_modifiers, CopyTiming::default(), false),
                    COPY_TIMEOUT,
                    COPY_POLL_INTERVAL,
                    restore_clipboard,
                )
                .map(|out| out.text)
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = display;
                Err(PlatformError::GamescopeBridge(
                    "Gamescope X11 bridge is only supported on Linux".into(),
                ))
            }
        }
    }
}

/// Writes `text` to the target clipboard and optionally returns the previous clipboard contents.
pub fn write_clipboard_for_target(
    target: &ClipboardTarget,
    text: &str,
    save_previous: bool,
) -> Option<String> {
    match target {
        ClipboardTarget::HostWayland | ClipboardTarget::Windows => {
            let mut clip = match SystemClipboard::new() {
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
            #[cfg(target_os = "linux")]
            {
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
            #[cfg(not(target_os = "linux"))]
            {
                let _ = (display, text, save_previous);
                None
            }
        }
    }
}

/// Restores `previous` text to the target clipboard (best-effort).
pub fn restore_clipboard_for_target(target: &ClipboardTarget, previous: &str) {
    match target {
        ClipboardTarget::HostWayland | ClipboardTarget::Windows => {
            if let Ok(mut clip) = SystemClipboard::new() {
                let _ = clip.write_text(previous);
            }
        }
        ClipboardTarget::GamescopeX11 { display } => {
            #[cfg(target_os = "linux")]
            {
                let mut clip = X11Clipboard::new(display.clone());
                let _ = clip.write_text(previous);
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = (display, previous);
            }
        }
    }
}

/// Prints live platform diagnostics for the active OS (`probe` subcommand).
#[must_use]
pub fn run_platform_probe() -> ExitCode {
    #[cfg(target_os = "linux")]
    probe_linux();
    #[cfg(windows)]
    probe_windows();

    let candidates = discover_poe2_client_txt();
    if candidates.is_empty() {
        println!("steam_client_txt: none found");
    } else {
        for path in candidates {
            println!(
                "steam_client_txt: {} (exists={})",
                path.display(),
                path.exists()
            );
        }
    }

    ExitCode::SUCCESS
}

#[cfg(target_os = "linux")]
fn probe_linux() {
    match check_uinput_writable() {
        Ok(()) => println!("uinput: writable"),
        Err(err) => println!("uinput: {err}"),
    }

    match HyprlandClient::from_env() {
        Ok(client) => {
            println!("hyprland_socket: {}", client.socket_path().display());
            match client.cursor_pos() {
                Ok(pos) => println!("cursorpos: ({}, {})", pos.x, pos.y),
                Err(err) => println!("cursorpos: {err}"),
            }
            match client.monitors() {
                Ok(monitors) => {
                    for mon in &monitors {
                        println!(
                            "monitor: id={} name={} pos=({},{}) size={}x{} scale={} focused={}",
                            mon.id,
                            mon.name,
                            mon.x,
                            mon.y,
                            mon.width,
                            mon.height,
                            mon.scale,
                            mon.focused
                        );
                    }
                }
                Err(err) => println!("monitors: {err}"),
            }
            match client.active_window() {
                Ok(Some(win)) => {
                    println!(
                        "activewindow: class={} title={:?} pid={} xwayland={} fullscreen={} poe2={}",
                        win.class,
                        win.title,
                        win.pid,
                        win.xwayland,
                        win.fullscreen,
                        is_poe2_window(&win)
                    );
                    if let Ok(pid) = u32::try_from(win.pid) {
                        match detect_gamescope(pid) {
                            Ok(Some(gs)) => println!(
                                "gamescope: detected pid={} inner_display={:?} poe2_pid={:?}",
                                gs.gamescope_pid, gs.inner_display, gs.poe2_pid
                            ),
                            Ok(None) => println!("gamescope: none"),
                            Err(err) => println!("gamescope: {err}"),
                        }
                    }
                }
                Ok(None) => println!("activewindow: none"),
                Err(err) => println!("activewindow: {err}"),
            }
        }
        Err(err) => println!("hyprland: {err}"),
    }

    if let Some(gs) = find_running_gamescope_poe2() {
        println!(
            "running_gamescope_poe2: pid={} headless={} inner_display={:?} poe2_pid={:?}",
            gs.gamescope_pid, gs.headless, gs.inner_display, gs.poe2_pid
        );
        if let Some(display) = &gs.inner_display {
            let mut x11 = X11Clipboard::new(display.clone());
            match x11.read_text() {
                Ok(Some(text)) => println!(
                    "gamescope_x11_clipboard ({display}): readable ({} bytes)",
                    text.len()
                ),
                Ok(None) => {
                    println!("gamescope_x11_clipboard ({display}): readable (empty)");
                }
                Err(err) => println!("gamescope_x11_clipboard ({display}): {err}"),
            }
        }
    } else {
        println!("running_gamescope_poe2: none");
    }
}

#[cfg(windows)]
fn probe_windows() {
    let fg = query_foreground_window();
    println!(
        "foreground: process={} title={:?} pid={} poe2={} elevated_access_denied={}",
        fg.process_name, fg.title, fg.pid, fg.is_poe2, fg.elevated_access_denied
    );
    match win_cursor_pos() {
        Ok(pos) => println!("cursorpos: ({}, {})", pos.x, pos.y),
        Err(err) => println!("cursorpos: {err}"),
    }
    match win_monitors() {
        Ok(monitors) => {
            for mon in &monitors {
                println!(
                    "monitor: id={} name={} pos=({},{}) size={}x{} scale={:.2} focused={}",
                    mon.id, mon.name, mon.x, mon.y, mon.width, mon.height, mon.scale, mon.focused
                );
            }
        }
        Err(err) => println!("monitors: {err}"),
    }
    println!("ipc_pipe: {}", bargain_platform::PIPE_NAME);
}
