//! Popup footer bar with `Browser`, Craft of Exile (`CoE`), `Re-search`, timing, and `Esc` hint.

use anomaly_rune_ui::{Button, ButtonSize, ButtonTone, Paint, surface};
use bargain_trade::craft_of_exile_poe2_url;
use rune::{El, row, spacer, text};

use crate::popup_header::is_pure_currency;
use crate::state::{ActiveCheck, OverlayState, SearchOutcome};
use crate::theme::safe_open_url;

/// Renders the bottom action bar inside the active price-check popup.
#[must_use]
pub fn footer_bar(state: &OverlayState, active: &ActiveCheck, p: Paint) -> El {
    let browser_url = active.outcome.browser_url().to_owned();
    let pure_currency = is_pure_currency(active);
    let hide_research =
        pure_currency && matches!(active.outcome, SearchOutcome::ManualReady { .. });
    let coe_url = (!pure_currency && !active.raw_text.trim().is_empty())
        .then(|| craft_of_exile_poe2_url(&active.raw_text));
    let timing = match active.search_ms {
        Some(ms) => format!("{} · {}ms+{ms}ms", active.league, active.copy_ms),
        None => format!("{} · {}ms", active.league, active.copy_ms),
    };

    let mut bar = row().w_full().gap(6.0).center_y();
    bar = bar.child(
        Button::new("Browser")
            .key("footer-browser")
            .label("Open search in Browser")
            .tone(ButtonTone::Neutral)
            .size(ButtonSize::Small)
            .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &browser_url))
            .build(p),
    );
    if let Some(url) = coe_url {
        bar = bar.child(
            Button::new("CoE")
                .key("footer-coe")
                .label("Send item to Craft of Exile (PoE 2)")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &url))
                .build(p),
        );
    }
    if !hide_research {
        bar = bar.child(
            Button::new("Re-search")
                .key("footer-research")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press(OverlayState::trigger_research)
                .build(p),
        );
    }
    bar = bar.child(spacer());
    if state.hold_active && !state.hold_pinned {
        bar = bar.child(
            Button::new("Hold · Pin")
                .key("footer-pin")
                .tone(ButtonTone::GhostMuted)
                .size(ButtonSize::Small)
                .on_press(OverlayState::pin_overlay)
                .build(p),
        );
    }
    bar.child(text(timing).font(p.tabular(p.meta())).color(p.faint()))
        .child(surface::mini_caps(p, "esc-hint", &["Esc"], 18.0))
}
