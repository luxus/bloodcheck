//! Phase 0 `bargain_poe2` transparent Wayland layer-shell hello overlay.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

use std::time::Duration;

use bargain_parser::parse_raw_sections;
use bargain_platform::translate_to_output;
use bargain_trade::TradeError;
use rune::{
    App, AppHandle, AppSpec, Color, Cx, El, ExclusiveZone, KeyPolicy, OverlayInput, OverlayOptions,
    OverlayPlacement, OverlaySpec, TextStyle, WaylandLayer, col, el, row, text,
};

const BG_CARD: Color = Color {
    r: 0.08,
    g: 0.07,
    b: 0.06,
    a: 0.94,
};
const BORDER_GOLD: Color = Color {
    r: 0.68,
    g: 0.56,
    b: 0.34,
    a: 0.9,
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

const OVERLAY_WIDTH: f32 = 380.0;
const OVERLAY_HEIGHT: f32 = 152.0;

const FONT_TITLE: TextStyle = TextStyle::new(18.0, 600.0);
const FONT_SUBTITLE: TextStyle = TextStyle::new(12.0, 400.0);
const FONT_DETAIL: TextStyle = TextStyle::new(11.0, 400.0);
const FONT_BUTTON: TextStyle = TextStyle::new(12.0, 500.0);

struct AppState;

struct OverlayState {
    app: AppHandle<AppState>,
    sections_preview: usize,
    sample_error: String,
}

fn app_init() -> AppState {
    AppState
}

fn app_view(_: &AppState, _: &mut Cx<AppState>) -> El {
    el()
}

fn overlay_view(state: &OverlayState, _: &mut Cx<OverlayState>) -> El {
    let app = state.app.clone();
    let subtitle = format!(
        "Phase 0 · Wayland Layer-Shell · {} section(s)",
        state.sections_preview
    );
    let card = col()
        .w_full()
        .h_full()
        .padding(18.0)
        .gap(10.0)
        .radius(10.0)
        .fill(BG_CARD)
        .border(1.0, BORDER_GOLD)
        .hit()
        .child(
            row()
                .w_full()
                .child(text("bargain_poe2").font(FONT_TITLE).color(TEXT_MAIN)),
        )
        .child(text(subtitle).font(FONT_SUBTITLE).color(TEXT_MUTED))
        .child(
            text(format!("Error model ready: {}", state.sample_error))
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(
            row().w_full().child(
                el().padding(8.0)
                    .radius(6.0)
                    .fill(BTN_BG)
                    .hover(BTN_HOVER)
                    .border(1.0, BORDER_GOLD)
                    .hit()
                    .child(text("Close").font(FONT_BUTTON).color(TEXT_MAIN))
                    .on_press(move |_: &mut OverlayState| {
                        app.quit();
                    }),
            ),
        );

    el().w_full().h_full().child(card)
}

fn parse_auto_exit_secs() -> Option<u64> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--auto-exit-secs" {
            return args.next()?.parse::<u64>().ok();
        }
    }
    None
}

fn main() {
    let auto_exit_secs = parse_auto_exit_secs();
    let rect = translate_to_output(120.0, 120.0, 0.0, 0.0, OVERLAY_WIDTH, OVERLAY_HEIGHT);
    let sections_preview = parse_raw_sections("Item Class: Rings\n--------\nItem Level: 82").len();
    let sample_error = TradeError::CloudflareChallenge.to_string();

    let mut app = App::new(AppSpec::new("bargain_poe2", (1.0, 1.0), app_init, app_view))
        .windowless()
        .keep_running();
    let handle = app.handle();

    let overlay_state = OverlayState {
        app: handle.clone(),
        sections_preview,
        sample_error,
    };

    let overlay_spec = OverlaySpec::new(
        "bargain_poe2-overlay",
        (rect.width, rect.height),
        overlay_view,
    )
    .wayland_layer(WaylandLayer::Overlay)
    .exclusive_zone(ExclusiveZone::Ignore)
    .options(OverlayOptions {
        placement: Some(OverlayPlacement::Rect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }),
        input: OverlayInput::Regions,
        keys: KeyPolicy::None,
        ..Default::default()
    })
    .on_created(|created| {
        eprintln!("bargain_poe2 overlay created: {created:?}");
    });

    let overlay = app.overlay(overlay_spec, overlay_state);
    overlay.show();

    if let Some(secs) = auto_exit_secs {
        let quit_handle = handle;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(secs));
            quit_handle.quit();
        });
    }

    app.run();
}
