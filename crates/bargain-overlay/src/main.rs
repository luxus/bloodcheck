//! Phase 1 `bargain_poe2` interactive Wayland layer-shell spike binary.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

mod cli;
mod query_builder;
mod state;
mod worker;

use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bargain_platform::TriggerServer;
use rune::{
    App, AppSpec, Color, Cx, El, ExclusiveZone, KeyEvent, KeyPolicy, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, PointerButton, TextStyle, Tx, WaylandLayer, col, el, row, text,
    text_input,
};

use crate::cli::{
    CliMode, DaemonOptions, parse_args, print_help, run_parse, run_probe, run_search, run_trigger,
};
use crate::state::{AppState, OverlayState, SpikePhase};
use crate::worker::{
    OVERLAY_HEIGHT, OVERLAY_WIDTH, TriggerSource, WorkerCommand, run_price_check_worker,
    run_trigger_server,
};

const BG_CARD: Color = Color {
    r: 0.08,
    g: 0.07,
    b: 0.06,
    a: 0.95,
};
const BG_INPUT: Color = Color {
    r: 0.14,
    g: 0.12,
    b: 0.10,
    a: 1.0,
};
const BORDER_GOLD: Color = Color {
    r: 0.68,
    g: 0.56,
    b: 0.34,
    a: 0.92,
};
const TEXT_MAIN: Color = Color {
    r: 0.95,
    g: 0.92,
    b: 0.85,
    a: 1.0,
};
const TEXT_MUTED: Color = Color {
    r: 0.68,
    g: 0.64,
    b: 0.56,
    a: 1.0,
};
const TEXT_ERROR: Color = Color {
    r: 0.94,
    g: 0.48,
    b: 0.44,
    a: 1.0,
};
const BTN_BG: Color = Color {
    r: 0.22,
    g: 0.18,
    b: 0.13,
    a: 1.0,
};
const BTN_HOVER: Color = Color {
    r: 0.32,
    g: 0.26,
    b: 0.18,
    a: 1.0,
};

const FONT_TITLE: TextStyle = TextStyle::new(17.0, 600.0);
const FONT_BODY: TextStyle = TextStyle::new(12.0, 400.0);
const FONT_DETAIL: TextStyle = TextStyle::new(11.0, 400.0);
const FONT_BUTTON: TextStyle = TextStyle::new(11.5, 500.0);

fn app_view(_: &AppState, _: &mut Cx<AppState>) -> El {
    el()
}

fn on_portal_shortcut(state: &mut AppState, _: &mut Tx) {
    if let Some(tx) = &state.trigger_tx {
        let _ = tx.send(WorkerCommand::PriceCheck(TriggerSource::Portal));
    }
}

fn on_outside_press(state: &mut OverlayState, _: PointerButton, _: &mut Tx) {
    state.dismiss();
}

fn on_overlay_key(state: &mut OverlayState, event: &KeyEvent, _: &mut Tx) -> bool {
    if matches!(event.key, rune::Key::Escape) {
        state.release_keys();
        state.dismiss();
        return true;
    }
    false
}

fn phase_lines(phase: &SpikePhase) -> (String, String, String, Color) {
    match phase {
        SpikePhase::Hidden => ("Hidden".into(), String::new(), String::new(), TEXT_MUTED),
        SpikePhase::Copying { source } => (
            "Copying hovered item…".into(),
            format!("source={source:?}"),
            String::new(),
            TEXT_MUTED,
        ),
        SpikePhase::Showing {
            summary,
            raw_preview,
            sections_count,
            latency_ms,
            target_label,
        } => (
            format!("{summary} ({latency_ms} ms, {sections_count} sec)"),
            raw_preview.clone(),
            format!("target: {target_label}"),
            TEXT_MAIN,
        ),
        SpikePhase::GameNotFocused { active_class } => (
            "PoE 2 is not focused — Ctrl+C skipped".into(),
            format!("focused window: {active_class}"),
            "focus Path of Exile 2 or pass --allow-unfocused".into(),
            TEXT_MUTED,
        ),
        SpikePhase::Error {
            message,
            latency_ms,
        } => (
            format!("Error ({latency_ms} ms)"),
            message.clone(),
            String::new(),
            TEXT_ERROR,
        ),
    }
}

fn overlay_view(state: &OverlayState, _: &mut Cx<OverlayState>) -> El {
    let (status_line, detail_line, target_line, status_color) = phase_lines(&state.phase);

    let keys_label = if state.keys_active {
        "Keys: Focused"
    } else {
        "Keys: None"
    };

    let card = col()
        .w_full()
        .h_full()
        .padding(16.0)
        .gap(8.0)
        .radius(10.0)
        .fill(BG_CARD)
        .border(1.0, BORDER_GOLD)
        .hit()
        .child(
            row().w_full().child(
                text("bargain_poe2 · Phase 1 Spike")
                    .font(FONT_TITLE)
                    .color(TEXT_MAIN),
            ),
        )
        .child(
            text(clip_line(&status_line, 52))
                .font(FONT_BODY)
                .color(status_color),
        )
        .child(
            text(clip_line(&detail_line, 56))
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(
            text(clip_line(&target_line, 56))
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(
            el().w_full()
                .padding(6.0)
                .radius(6.0)
                .fill(BG_INPUT)
                .border(1.0, BORDER_GOLD)
                .hit()
                .on_press(|s: &mut OverlayState| s.request_keys())
                .child(
                    text_input(&state.filter, FONT_BODY)
                        .key("spike-filter")
                        .color(TEXT_MAIN)
                        .on_edit(|s: &mut OverlayState| &mut s.filter),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(action_button(keys_label, |s: &mut OverlayState| {
                    if s.keys_active {
                        s.release_keys();
                    } else {
                        s.request_keys();
                    }
                }))
                .child(action_button("Close", |s: &mut OverlayState| {
                    s.dismiss();
                }))
                .child(action_button("Quit", |s: &mut OverlayState| {
                    s.app.quit();
                })),
        );

    el().w_full().h_full().child(card)
}

fn clip_line(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn action_button(label: &'static str, on_press: fn(&mut OverlayState)) -> El {
    el().padding(7.0)
        .radius(6.0)
        .fill(BTN_BG)
        .hover(BTN_HOVER)
        .border(1.0, BORDER_GOLD)
        .hit()
        .child(text(label).font(FONT_BUTTON).color(TEXT_MAIN))
        .on_press(on_press)
}

fn run_daemon(opts: DaemonOptions) -> ExitCode {
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    let app_tx = worker_tx.clone();

    let mut app = App::new(AppSpec::new(
        "bargain_poe2",
        (1.0, 1.0),
        || AppState { trigger_tx: None },
        app_view,
    ))
    .init(move || AppState {
        trigger_tx: Some(app_tx.clone()),
    })
    .windowless()
    .keep_running();

    if opts.enable_portal {
        app = app.global_shortcut_named(
            "ctrl+d",
            "price-check",
            "Price check hovered PoE 2 item",
            on_portal_shortcut,
        );
    }

    let app_handle = app.handle();
    let overlay_spec = OverlaySpec::new(
        "bargain_poe2-overlay",
        (OVERLAY_WIDTH, OVERLAY_HEIGHT),
        overlay_view,
    )
    .wayland_layer(WaylandLayer::Overlay)
    .exclusive_zone(ExclusiveZone::Ignore)
    .options(OverlayOptions {
        placement: Some(OverlayPlacement::Rect {
            x: 120.0,
            y: 120.0,
            width: OVERLAY_WIDTH,
            height: OVERLAY_HEIGHT,
        }),
        input: OverlayInput::Regions,
        keys: KeyPolicy::OnDemand,
        ..Default::default()
    })
    .outside("bargain_poe2-outside", on_outside_press)
    .on_key(on_overlay_key)
    .on_created(|created| {
        eprintln!("bargain_poe2 overlay created: {created:?}");
    });

    let overlay = app.overlay(
        overlay_spec,
        OverlayState::new(app_handle.clone(), opts.show_on_start),
    );
    let overlay_for_state = overlay.clone();
    overlay.update(move |state, _| {
        state.overlay = Some(overlay_for_state);
    });

    if opts.show_on_start {
        overlay.show();
    }

    let worker_overlay = overlay;
    let worker_app = app_handle.clone();
    let allow_unfocused = opts.allow_unfocused;
    thread::spawn(move || {
        run_price_check_worker(worker_rx, &worker_overlay, &worker_app, allow_unfocused);
    });

    match TriggerServer::bind() {
        Ok(server) => {
            eprintln!("bargain_poe2 trigger socket: {}", server.path().display());
            let ipc_app = app_handle.clone();
            thread::spawn(move || {
                run_trigger_server(&server, &worker_tx, &ipc_app);
            });
        }
        Err(err) => {
            eprintln!("bargain_poe2 trigger server disabled: {err}");
        }
    }

    if let Some(secs) = opts.auto_exit_secs {
        let quit_handle = app_handle;
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(secs));
            quit_handle.quit();
        });
    }

    app.run();
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(CliMode::Daemon(opts)) => run_daemon(opts),
        Ok(CliMode::Trigger { cmd, delay_ms }) => run_trigger(cmd, delay_ms),
        Ok(CliMode::Parse { file }) => run_parse(file.as_ref()),
        Ok(CliMode::Search { league, file }) => run_search(&league, file.as_ref()),
        Ok(CliMode::Probe) => run_probe(),
        Ok(CliMode::Help) => {
            print_help();
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("error: {msg}");
            print_help();
            ExitCode::FAILURE
        }
    }
}
