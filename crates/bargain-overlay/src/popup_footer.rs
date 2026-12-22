//! Popup footer bar with `Instant` status toggle, fallback actions, and `Esc` hint.

use anomaly_rune_ui::{Button, ButtonSize, ButtonTone, Paint, surface};
use rune::{El, row, spacer, text};

use crate::popup_header::is_pure_currency;
use crate::state::{ActiveCheck, OverlayState, SearchOutcome, listing_status_label};

/// Renders the bottom action bar inside the active price-check popup.
#[must_use]
pub fn footer_bar(state: &OverlayState, active: &ActiveCheck, p: Paint) -> El {
    let pure_currency = is_pure_currency(active);
    let hide_status = pure_currency && matches!(active.outcome, SearchOutcome::ManualReady { .. });
    let no_mod_card = active.mods.is_empty();
    let source_prefix = active
        .economy
        .as_ref()
        .map_or_default(|entry| format!("{} · ", entry.source.label()));
    let timing = match active.search_ms {
        Some(ms) => format!(
            "{source_prefix}{} · {}ms+{ms}ms",
            active.league, active.copy_ms
        ),
        None => format!("{source_prefix}{} · {}ms", active.league, active.copy_ms),
    };

    let mut bar = row().w_full().gap(6.0).center_y();
    if no_mod_card {
        if !pure_currency {
            bar = bar.child(
                Button::new("Search")
                    .key("footer-search")
                    .help("Run trade2 search with current filters")
                    .tone(ButtonTone::Primary)
                    .size(ButtonSize::Small)
                    .on_press(OverlayState::trigger_research)
                    .build(p),
            );
        }
        bar = bar.child(
            Button::new("Browser")
                .key("footer-browser")
                .label("Open search in Browser")
                .help("Open this search on pathofexile.com/trade2")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(OverlayState::open_in_browser)
                .build(p),
        );
    }
    if !hide_status {
        let status_lbl = listing_status_label(&active.item_filters.listing_status);
        bar = bar.child(
            Button::new(status_lbl)
                .key("footer-listing-status")
                .label("Cycle listing status (Instant / All Online / Online / Any)")
                .help("Cycle listing status (Instant / All Online / Online / Any)")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(OverlayState::cycle_listing_status)
                .build(p),
        );
    }
    bar = bar.child(spacer());
    if state.hold_active && !state.hold_pinned {
        bar = bar.child(
            Button::new("Hold · Pin")
                .key("footer-pin")
                .help("Pin overlay open after releasing hold hotkey")
                .tone(ButtonTone::GhostMuted)
                .size(ButtonSize::Small)
                .on_press(OverlayState::pin_overlay)
                .build(p),
        );
    }
    bar.child(text(timing).font(p.tabular(p.meta())).color(p.faint()))
        .child(surface::mini_caps(p, "esc-hint", &["Esc"], 18.0).help("Press Esc to close overlay"))
}
