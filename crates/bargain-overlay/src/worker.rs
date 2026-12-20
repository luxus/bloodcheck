//! Background worker loops for trigger IPC, platform probing, uinput copy, and clipboard reads.

use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use bargain_parser::parse_raw_sections;
use bargain_platform::{
    ClipboardTarget, CopyTiming, HyprlandClient, OverlayRect, PlatformError, TriggerCommand,
    TriggerServer, UinputInjector, WaylandClipboard, X11Clipboard, copy_item_with_sentinel,
    detect_gamescope, is_poe2_window, placement_for_cursor,
};
use rune::{AppHandle, OverlayHandle, OverlayPlacement};

use crate::state::{AppState, OverlayState, SpikePhase};

pub const OVERLAY_WIDTH: f32 = 420.0;
pub const OVERLAY_HEIGHT: f32 = 240.0;

const COPY_TIMEOUT: Duration = Duration::from_millis(450);
const COPY_POLL_INTERVAL: Duration = Duration::from_millis(12);
const PREVIEW_LIMIT: usize = 58;

/// Origin of a price-check trigger for spike latency logging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSource {
    UnixSocket,
    Portal,
}

/// Messages processed by the background price-check worker thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerCommand {
    PriceCheck(TriggerSource),
    ToggleOverlay,
    Quit,
}

/// Worker body: accepts commands on the local Unix trigger socket and forwards them.
pub fn run_trigger_server(
    server: &TriggerServer,
    worker_tx: &Sender<WorkerCommand>,
    app: &AppHandle<AppState>,
) {
    loop {
        match server.accept_command() {
            Ok(TriggerCommand::PriceCheck) => {
                if worker_tx
                    .send(WorkerCommand::PriceCheck(TriggerSource::UnixSocket))
                    .is_err()
                {
                    break;
                }
            }
            Ok(TriggerCommand::ToggleOverlay) => {
                if worker_tx.send(WorkerCommand::ToggleOverlay).is_err() {
                    break;
                }
            }
            Ok(TriggerCommand::Ping) => {}
            Ok(TriggerCommand::Quit) => {
                let _ = worker_tx.send(WorkerCommand::Quit);
                app.quit();
                break;
            }
            Err(err) => {
                eprintln!("bargain_poe2 trigger server: {err}");
            }
        }
    }
}

/// Worker body: executes Hyprland queries, Gamescope detection, uinput copy, and overlay updates.
pub fn run_price_check_worker(
    rx: Receiver<WorkerCommand>,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
    allow_unfocused: bool,
) {
    let mut injector = match UinputInjector::new() {
        Ok(dev) => Some(dev),
        Err(err) => {
            eprintln!("bargain_poe2 uinput pre-init failed: {err}");
            None
        }
    };
    let mut visible = false;

    for cmd in rx {
        match cmd {
            WorkerCommand::Quit => {
                app.quit();
                break;
            }
            WorkerCommand::ToggleOverlay => {
                visible = !visible;
                if visible {
                    if let Ok(client) = HyprlandClient::from_env()
                        && let (Ok(cursor), Ok(monitors)) = (client.cursor_pos(), client.monitors())
                    {
                        let (_, rect) =
                            placement_for_cursor(cursor, &monitors, OVERLAY_WIDTH, OVERLAY_HEIGHT);
                        overlay.set_placement(Some(to_placement(rect)));
                    }
                    overlay.update(|state, _| {
                        state.phase = SpikePhase::Showing {
                            summary: "Spike toggled via Unix trigger IPC".into(),
                            raw_preview:
                                "Click the filter field to verify on-demand keyboard focus.".into(),
                            sections_count: 0,
                            latency_ms: 0,
                            target_label: "toggle".into(),
                        };
                    });
                    overlay.show();
                } else {
                    overlay.update(|state, _| state.dismiss());
                }
            }
            WorkerCommand::PriceCheck(source) => {
                visible = true;
                handle_price_check(source, &mut injector, overlay, allow_unfocused);
            }
        }
    }
}

fn handle_price_check(
    source: TriggerSource,
    injector: &mut Option<UinputInjector>,
    overlay: &OverlayHandle<OverlayState>,
    allow_unfocused: bool,
) {
    let started = Instant::now();
    overlay.update(move |state, _| {
        state.phase = SpikePhase::Copying { source };
    });

    let (target_label, clipboard_target, rect, poe2_focused, active_class) = resolve_context();
    overlay.set_placement(Some(to_placement(rect)));

    if !poe2_focused && !allow_unfocused {
        let latency_ms = started.elapsed().as_millis();
        eprintln!(
            "spike price-check skipped: GameNotFocused active_class={active_class} latency_ms={latency_ms} source={source:?}"
        );
        overlay.update(move |state, _| {
            state.phase = SpikePhase::GameNotFocused { active_class };
        });
        overlay.show();
        return;
    }

    let copy_result = perform_copy(injector, &clipboard_target);
    let latency_ms = started.elapsed().as_millis();

    match copy_result {
        Ok(text) => {
            let sections = parse_raw_sections(&text);
            let sections_count = sections.len();
            let raw_preview = truncate_preview(&text, PREVIEW_LIMIT);
            let summary = format!("poe2_focused={poe2_focused} · {source:?}");
            eprintln!(
                "spike price-check ok: latency_ms={latency_ms} source={source:?} target={target_label} poe2_focused={poe2_focused} sections={sections_count} rect=({:.0},{:.0} {:.0}x{:.0})",
                rect.x, rect.y, rect.width, rect.height
            );
            overlay.update(move |state, _| {
                state.phase = SpikePhase::Showing {
                    summary,
                    raw_preview,
                    sections_count,
                    latency_ms,
                    target_label,
                };
            });
        }
        Err(err) => {
            let message = format!("{err} (target={target_label}, poe2_focused={poe2_focused})");
            eprintln!(
                "spike price-check err: latency_ms={latency_ms} source={source:?} target={target_label} err={err}"
            );
            overlay.update(move |state, _| {
                state.phase = SpikePhase::Error {
                    message,
                    latency_ms,
                };
            });
        }
    }

    overlay.show();
}

fn resolve_context() -> (String, ClipboardTarget, OverlayRect, bool, String) {
    let default_rect = OverlayRect {
        x: 120.0,
        y: 120.0,
        width: OVERLAY_WIDTH,
        height: OVERLAY_HEIGHT,
    };

    let Ok(client) = HyprlandClient::from_env() else {
        return (
            "HostWayland (no Hyprland IPC)".into(),
            ClipboardTarget::HostWayland,
            default_rect,
            false,
            "unknown".into(),
        );
    };

    let rect = match (client.cursor_pos(), client.monitors()) {
        (Ok(cursor), Ok(monitors)) => {
            placement_for_cursor(cursor, &monitors, OVERLAY_WIDTH, OVERLAY_HEIGHT).1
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

fn perform_copy(
    injector: &mut Option<UinputInjector>,
    target: &ClipboardTarget,
) -> Result<String, PlatformError> {
    if injector.is_none() {
        *injector = Some(UinputInjector::new()?);
    }
    let Some(dev) = injector.as_mut() else {
        return Err(PlatformError::UinputIo("virtual keyboard missing".into()));
    };

    match target {
        ClipboardTarget::HostWayland => {
            let mut clip = WaylandClipboard::new()?;
            copy_item_with_sentinel(
                &mut clip,
                || dev.send_copy(&[], CopyTiming::default(), false),
                COPY_TIMEOUT,
                COPY_POLL_INTERVAL,
                true,
            )
            .map(|out| out.text)
        }
        ClipboardTarget::GamescopeX11 { display } => {
            let mut clip = X11Clipboard::new(display.clone());
            copy_item_with_sentinel(
                &mut clip,
                || dev.send_copy(&[], CopyTiming::default(), false),
                COPY_TIMEOUT,
                COPY_POLL_INTERVAL,
                true,
            )
            .map(|out| out.text)
        }
    }
}

fn to_placement(rect: OverlayRect) -> OverlayPlacement {
    OverlayPlacement::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}

fn truncate_preview(text: &str, max_chars: usize) -> String {
    let single_line = text.replace(['\r', '\n'], " · ");
    let mut out: String = single_line.chars().take(max_chars).collect();
    if single_line.chars().count() > max_chars {
        out.push('…');
    }
    out
}
