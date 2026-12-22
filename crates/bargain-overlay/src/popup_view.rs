//! Wayland layer-shell price-check popup built on `anomaly-rune-ui` (`DensityProfile::Vault`).

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, DensityProfile, Paint, StatusPill, SurfaceLevel, Tone,
    surface,
};
use bargain_parser::whisper_reply_templates;
use bargain_trade::{
    EconomyEntry, EconomySource, PriceCheckResult, PriceDistribution, TradeListing,
};
use rune::{
    Color, Cx, El, LineCap, ScrollSpec, Shape, canvas, col, edit_access_opt, el, row, spacer, text,
    text_input,
};
use rune_kit::ScrollBarStyle;

pub const TOAST_WIDTH: f32 = 216.0;
pub const TOAST_HEIGHT: f32 = 38.0;

use crate::icon_cache::currency_amount_el;
use crate::popup_footer::footer_bar;
use crate::popup_header::{close_button, header_bar, is_pure_currency, properties_and_toggles_bar};
use crate::state::{
    ActiveCheck, ModFilterMode, ModFilterRow, OverlayState, PriceCheckPhase, SearchOutcome,
    TravelStatus, WhisperNotice,
};
use crate::theme::{
    clip_line, compact_filter_chip, compact_indexed, compact_mod_toggle, format_amount,
    origin_badge, safe_open_url, short_currency,
};

/// Desired scrollable height for the modifier list card based on parsed modifier count.
#[must_use]
pub fn desired_mods_height(mod_count: usize) -> f32 {
    if mod_count == 0 {
        return 42.0;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "modifier count is small and fits exactly in f32 mantissa"
    )]
    let raw = (mod_count as f32) * 28.0 + 8.0;
    raw.clamp(64.0, 320.0)
}

/// Computes a compact pre-search popup logical height before search results are opened.
#[must_use]
pub fn compact_popup_height(
    mod_count: usize,
    has_economy: bool,
    pure_economy: bool,
    monitor_logical_height: Option<f32>,
) -> f32 {
    if pure_economy {
        return 285.0;
    }
    if mod_count == 0 {
        return if has_economy { 310.0 } else { 220.0 };
    }
    let econ_h = if has_economy { 96.0 } else { 0.0 };
    let desired = (290.0 + desired_mods_height(mod_count) + econ_h).clamp(360.0, 680.0);
    clamp_to_monitor(desired, monitor_logical_height, 360.0)
}

/// Computes expanded popup logical height (with search results) clamped to the active monitor.
#[must_use]
pub fn popup_height_for_mods(
    mod_count: usize,
    has_economy: bool,
    monitor_logical_height: Option<f32>,
) -> f32 {
    let mods_h = if mod_count == 0 {
        0.0
    } else {
        desired_mods_height(mod_count)
    };
    let econ_h = if has_economy { 96.0 } else { 0.0 };
    let desired = (580.0 + mods_h + econ_h).clamp(620.0, 1040.0);
    clamp_to_monitor(desired, monitor_logical_height, 520.0)
}

fn clamp_to_monitor(desired: f32, monitor_logical_height: Option<f32>, min_floor: f32) -> f32 {
    if let Some(mon_h) = monitor_logical_height
        && mon_h.is_finite()
        && mon_h > 0.0
    {
        return desired.min((mon_h - 48.0).max(min_floor));
    }
    desired
}

/// Top-level Rune view builder for the `bargain_poe2-overlay` layer-shell surface.
#[must_use]
pub fn overlay_view(state: &OverlayState, cx: &mut Cx<OverlayState>) -> El {
    let p = crate::themes::theme_paint(cx, &state.theme, state.dark, DensityProfile::Vault);

    let body = match &state.phase {
        PriceCheckPhase::Hidden => el().key("popup-hidden"),
        PriceCheckPhase::GameNotFocused { active_class } => status_popup(
            p,
            "bargain_poe2",
            Some(
                Callout::warning("unfocused", "Path of Exile 2 is not focused")
                    .description(format!("Active window: {active_class}. Ctrl+C skipped."))
                    .build(p),
            ),
            false,
            false,
        )
        .key("popup-status-unfocused"),
        PriceCheckPhase::NoItem { detail } => mini_toast(p, detail).key("popup-toast-no-item"),
        PriceCheckPhase::Error { message } => status_popup(
            p,
            "Price check error",
            Some(
                Callout::danger("copy-err", "Unable to check item")
                    .description(message.clone())
                    .build(p),
            ),
            false,
            true,
        )
        .key("popup-status-error"),
        PriceCheckPhase::ItemSearch(search) => {
            crate::item_search::item_search_view(state, search, p).key("popup-item-search")
        }
        PriceCheckPhase::Active(active) => active_popup(state, active, p).key("popup-active"),
    };

    let is_visible = !matches!(state.phase, PriceCheckPhase::Hidden);
    let root = el().w_full().h_full().child(body);
    if is_visible {
        root.on_escape(|s: &mut OverlayState, _| s.dismiss())
    } else {
        root
    }
}

fn mini_toast(p: Paint, message: &str) -> El {
    let pill = row()
        .w_full()
        .h_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .hit()
        .on_press(OverlayState::dismiss)
        .child(el().size(7.0, 7.0).radius(3.5).fill(p.tone(Tone::Warning)))
        .child(
            text(clip_line(message, 32))
                .font(p.strong())
                .color(p.text()),
        );
    crate::themes::themed_surface(pill, p, SurfaceLevel::Overlay, p.m.radii.lg)
}

fn status_popup(
    p: Paint,
    title: &str,
    callout: Option<El>,
    pulsing: bool,
    show_settings: bool,
) -> El {
    let mut actions = row()
        .key("status-actions")
        .w_full()
        .gap(8.0)
        .child(spacer());
    if show_settings {
        actions = actions.child(
            Button::new("Settings")
                .key("status-settings")
                .help("Open Settings")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(OverlayState::open_settings)
                .build(p),
        );
    }
    actions = actions.child(
        Button::new("Close")
            .key("status-close")
            .help("Dismiss popup (Esc)")
            .tone(ButtonTone::Ghost)
            .size(ButtonSize::Small)
            .on_press(OverlayState::dismiss)
            .build(p),
    );

    let mut head = row().w_full().gap(8.0).center_y();
    if pulsing {
        head = head.child(p.pulsing_dot(Tone::Accent));
    }
    head = head
        .child(text(title).font(p.strong()).color(p.text()))
        .child(spacer())
        .child(close_button(p));

    let card = col()
        .w_full()
        .h_full()
        .padding(14.0)
        .gap(12.0)
        .hit()
        .child(head)
        .children(callout)
        .child(spacer())
        .child(actions);

    crate::themes::themed_surface(card, p, SurfaceLevel::Overlay, p.m.radii.xl)
}

fn active_popup(state: &OverlayState, active: &ActiveCheck, p: Paint) -> El {
    let pure_currency = is_pure_currency(active);
    let mut card = col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .hit()
        .on_press(OverlayState::pin_overlay)
        .child(header_bar(state, active, p));

    if !pure_currency && let Some(bar) = properties_and_toggles_bar(active, p) {
        card = card.child(bar);
    }
    if let Some(entry) = &active.economy {
        card = card.child(economy_card(state, entry, &active.primary_currency, p));
    }
    if !active.mods.is_empty() {
        card = card.child(modifiers_card(state, active, p));
    }
    let show_outcome =
        !matches!(active.outcome, SearchOutcome::ManualReady { .. }) || pure_currency;
    if show_outcome {
        card = card.child(outcome_card(state, active, state.has_poesessid, p));
    } else {
        card = card.child(spacer());
    }

    if let Some(whisper) = &state.recent_whisper {
        card = card.child(whisper_strip(whisper, p));
    }
    card = card.child(footer_bar(state, active, p));

    crate::themes::themed_surface(card, p, SurfaceLevel::Overlay, p.m.radii.xl)
}

fn economy_card(
    state: &OverlayState,
    entry: &EconomyEntry,
    primary_currency: &str,
    p: Paint,
) -> El {
    let ((primary_cur, primary_amount), equivalents) = economy_price_parts(entry, primary_currency);
    let trend_positive = entry.change_pct.unwrap_or(0.0) >= 0.0;
    let trend_color = p.tone(if trend_positive {
        Tone::Success
    } else {
        Tone::Danger
    });

    let mut price_line = row().gap(8.0).center_y().child(currency_amount_el(
        state,
        primary_cur,
        &primary_amount,
        24.0,
        p.tabular(p.headline()),
        p.text(),
        p,
    ));
    if !equivalents.is_empty() {
        let mut eq_row = row()
            .gap(4.0)
            .center_y()
            .child(text("≈").font(p.meta()).color(p.faint()));
        for (idx, (cur_id, amt)) in equivalents.iter().enumerate() {
            if idx > 0 {
                eq_row = eq_row.child(text("·").font(p.meta()).color(p.faint()));
            }
            eq_row = eq_row.child(currency_amount_el(
                state,
                cur_id,
                amt,
                15.0,
                p.tabular(p.meta()),
                p.muted(),
                p,
            ));
        }
        price_line = price_line.child(eq_row);
    }

    let mut left = col().gap(4.0).child(price_line);
    if let Some(vol) = entry.volume {
        let vol_label = if entry.source == EconomySource::Poe2Scout {
            format!("{} listed", format_compact_count(vol))
        } else if let Some(cur) = entry.volume_currency.as_deref() {
            format!(
                "{} {}/h traded",
                format_compact_count(vol),
                short_currency(cur)
            )
        } else {
            format!("{} traded/h", format_compact_count(vol))
        };
        left = left.child(text(vol_label).font(p.tabular(p.meta())).color(p.faint()));
    }

    let mut right = row().gap(8.0).center_y();
    if entry.sparkline.len() >= 2 {
        let shape = build_sparkline_shape(&entry.sparkline, 110.0, 26.0, trend_color);
        right = right.child(el().size(110.0, 26.0).child(canvas(shape)));
    }
    if let Some(pct) = entry.change_pct {
        let sign = if pct >= 0.0 { "+" } else { "" };
        let days = entry.sparkline_days.unwrap_or(7);
        right = right.child(
            col()
                .gap(1.0)
                .child(
                    text(format!("{sign}{pct:.1}%"))
                        .font(p.tabular(p.strong()))
                        .color(trend_color),
                )
                .child(
                    text(format!("{days}d trend"))
                        .font(p.meta())
                        .color(p.faint()),
                ),
        );
    }

    let inner = row()
        .key("economy-card")
        .w_full()
        .gap(10.0)
        .padding(10.0)
        .center_y()
        .child(left)
        .child(spacer())
        .child(right);
    crate::themes::themed_surface(inner, p, SurfaceLevel::Card, p.m.radii.lg)
}

pub(crate) fn economy_price_parts(
    entry: &EconomyEntry,
    primary_currency: &str,
) -> ((&'static str, String), Vec<(&'static str, String)>) {
    if entry.divine_value >= 0.8 {
        let eq = if entry.chaos_value > 0.0 && entry.exalted_value > 0.0 {
            vec![
                ("chaos", format_compact_count(entry.chaos_value)),
                ("exalted", format_compact_count(entry.exalted_value)),
            ]
        } else {
            Vec::new()
        };
        (("divine", format_amount(entry.divine_value)), eq)
    } else if primary_currency == "chaos" && entry.chaos_value > 0.0 {
        let eq = if entry.exalted_value > 0.0 {
            vec![
                ("exalted", format_amount(entry.exalted_value)),
                ("divine", format_small_div(entry.divine_value)),
            ]
        } else {
            Vec::new()
        };
        (("chaos", format_amount(entry.chaos_value)), eq)
    } else {
        let eq = if entry.chaos_value > 0.0 {
            vec![
                ("chaos", format_amount(entry.chaos_value)),
                ("divine", format_small_div(entry.divine_value)),
            ]
        } else {
            Vec::new()
        };
        (("exalted", format_amount(entry.exalted_value)), eq)
    }
}

fn format_small_div(val: f64) -> String {
    if val >= 0.1 {
        format!("{val:.2}")
    } else {
        format!("{val:.3}")
    }
}

pub(crate) fn format_compact_count(val: f64) -> String {
    if val >= 1_000_000.0 {
        format!("{:.1}M", val / 1_000_000.0)
    } else if val >= 1_000.0 {
        format!("{:.1}k", val / 1_000.0)
    } else {
        format_amount(val)
    }
}

pub(crate) fn build_sparkline_shape(
    points: &[f64],
    width: f32,
    height: f32,
    color: Color,
) -> Shape {
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for &v in points {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    if !min_v.is_finite() || !max_v.is_finite() || points.len() < 2 {
        return Shape::new();
    }
    let span = (max_v - min_v).max(1e-6);
    let pad = 2.0_f32;
    let usable_w = (width - 2.0 * pad).max(1.0);
    let usable_h = (height - 2.0 * pad).max(1.0);
    let last_idx = points.len().saturating_sub(1);

    let coords: Vec<[f32; 2]> = points
        .iter()
        .enumerate()
        .map(|(idx, &val)| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "sparkline point counts are tiny and fit exactly in f32"
            )]
            let t = idx as f32 / last_idx.max(1) as f32;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "normalized ratio lies in 0.0..=1.0"
            )]
            let norm = ((val - min_v) / span) as f32;
            [pad + t * usable_w, pad + (1.0 - norm) * usable_h]
        })
        .collect();

    Shape::new().stroke_with(coords, false, 1.8, LineCap::Round, color)
}

fn whisper_strip(whisper: &WhisperNotice, p: Paint) -> El {
    let templates = whisper_reply_templates(&whisper.sender);
    let mut actions = row().gap(4.0).center_y();
    for (idx, (label, text_to_copy)) in templates.into_iter().enumerate() {
        actions = actions.child(
            Button::new(label)
                .key(format!("whisper-tpl-{idx}"))
                .help(format!("Copy to clipboard: {text_to_copy}"))
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut OverlayState| s.copy_text(text_to_copy.clone()))
                .build(p),
        );
    }

    let inner = col()
        .key("whisper-strip")
        .w_full()
        .gap(4.0)
        .px(8.0)
        .py(6.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    StatusPill::new("Whisper")
                        .key("whisper-badge")
                        .tone(Tone::Accent)
                        .compact(true)
                        .build(p)
                        .help("Incoming trade whisper from Client.txt"),
                )
                .child(
                    text(clip_line(&whisper.sender, 22))
                        .font(p.strong())
                        .color(p.text()),
                )
                .child(spacer())
                .child(
                    Button::new("×")
                        .key("whisper-dismiss")
                        .label("Dismiss whisper")
                        .help("Dismiss whisper notification")
                        .tone(ButtonTone::GhostMuted)
                        .size(ButtonSize::Small)
                        .on_press(OverlayState::dismiss_whisper)
                        .build(p),
                ),
        )
        .child(
            text(clip_line(&whisper.message, 74))
                .font(p.description())
                .color(p.muted()),
        )
        .child(actions);

    crate::themes::themed_surface(inner, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn modifiers_card(state: &OverlayState, active: &ActiveCheck, p: Paint) -> El {
    let inc_count = active
        .mods
        .iter()
        .filter(|m| m.mode == ModFilterMode::Include)
        .count();
    let exc_count = active
        .mods
        .iter()
        .filter(|m| m.mode == ModFilterMode::Exclude)
        .count();
    let total_count = active.mods.len();
    let section_title = if exc_count > 0 {
        format!("Modifiers (+{inc_count} / -{exc_count} of {total_count})")
    } else {
        format!("Modifiers ({inc_count}/{total_count})")
    };

    let mut list = col().w_full().gap(4.0).pr(10.0);
    if active.mods.is_empty() {
        list = list.child(
            el().padding(8.0).child(
                text("No modifier filters parsed for this item.")
                    .font(p.description())
                    .color(p.faint()),
            ),
        );
    } else {
        for (idx, row_state) in active.mods.iter().enumerate() {
            list = list.child(mod_filter_row(idx, row_state, p));
        }
    }

    let economy_reserve = if active.economy.is_some() { 96.0 } else { 0.0 };
    let show_outcome =
        !matches!(active.outcome, SearchOutcome::ManualReady { .. }) || is_pure_currency(active);
    let chrome_reserve = if show_outcome { 450.0 } else { 270.0 } + economy_reserve;
    let max_mods_h = (state.popup_height - chrome_reserve).clamp(110.0, 340.0);
    let mods_h = desired_mods_height(total_count).min(max_mods_h);
    let scroll_style = ScrollBarStyle::from_kit(p.k).always_visible();
    let scroll_list = scroll_style.fill_viewport(
        col()
            .key("mods-scroll")
            .w_full()
            .h(mods_h)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
    );

    let actions = row()
        .key("mod-actions")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            Button::new("Search")
                .key("mod-search")
                .help("Run trade2 search with selected filters")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .on_press(OverlayState::trigger_research)
                .build(p),
        )
        .child(
            Button::new("Browser")
                .key("mod-browser")
                .label("Open search in Browser")
                .help("Open this search on pathofexile.com/trade2")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(OverlayState::open_in_browser)
                .build(p),
        );

    let mod_header = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(p.section_label(&section_title))
        .child(spacer())
        .child(exact_values_toggle(active, p));

    let panel = col()
        .w_full()
        .gap(6.0)
        .padding(10.0)
        .child(mod_header)
        .child(scroll_list)
        .child(actions);

    crate::themes::themed_surface(panel, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn exact_values_toggle(active: &ActiveCheck, p: Paint) -> El {
    let pct = active.item_filters.range_percent();
    let (fill_label, fill_tone, fill_tooltip) = if active.item_filters.exact_values {
        (
            "Exact".to_owned(),
            Tone::Accent,
            format!("Using exact values; click to switch to ±{pct}%"),
        )
    } else {
        (
            format!("±{pct}%"),
            Tone::Neutral,
            format!("Using ±{pct}% range; click to switch to exact values"),
        )
    };
    compact_filter_chip(
        "toggle-exact-values",
        fill_label,
        fill_tooltip,
        fill_tone,
        false,
        p,
    )
    .on_press(OverlayState::toggle_exact_values)
}

fn bound_input(idx: usize, is_min: bool, edit: &rune::TextEdit, mod_text: &str, p: Paint) -> El {
    let (key, placeholder, label) = if is_min {
        (
            format!("mod-min-{idx}"),
            "min",
            format!("Minimum value for {mod_text}"),
        )
    } else {
        (
            format!("mod-max-{idx}"),
            "max",
            format!("Maximum value for {mod_text}"),
        )
    };

    let tip = format!("{label} (scroll wheel or ↑/↓; Shift = ±5)");
    let field = surface::control_field(
        el().w(44.0).px(5.0).py(2.0).child(
            text_input(edit, p.tabular(p.meta()))
                .key(key)
                .label(label)
                .single_line()
                .placeholder(placeholder, p.faint())
                .color(p.text())
                .on_edit_opt(edit_access_opt(move |s: &mut OverlayState| {
                    if is_min {
                        s.mod_min_edit_mut(idx)
                    } else {
                        s.mod_max_edit_mut(idx)
                    }
                }))
                .on_step(move |s: &mut OverlayState, delta, _| {
                    s.step_mod_bound(idx, is_min, delta);
                })
                .on_submit(|s: &mut OverlayState, _| s.trigger_research()),
        ),
        p,
        p.m.radii.sm,
        false,
    );

    field
        .key(format!("mod-bound-{idx}-{is_min}"))
        .help(tip)
        .hit()
        .on_press(OverlayState::request_keys)
        .on_wheel(move |s: &mut OverlayState, e: rune::WheelEvent, _| {
            let raw = e.ticks.unwrap_or_else(|| e.unrouted_dy.unwrap_or(e.dy));
            if raw.abs() < 0.01 {
                return false;
            }
            let dir = if raw > 0.0 { 1 } else { -1 };
            let mult = if e.mods.shift { 5 } else { 1 };
            s.step_mod_bound(idx, is_min, dir * mult);
            true
        })
}

fn mod_filter_row(idx: usize, mod_row: &ModFilterRow, p: Paint) -> El {
    let (badge_label, badge_tone) = origin_badge(mod_row.origin, mod_row.affix_slot);
    let can_toggle = mod_row.stat_id.is_some();
    let (check_label, check_tone, text_color) = if can_toggle {
        match mod_row.mode {
            ModFilterMode::Include => ("+", Tone::Accent, p.text()),
            ModFilterMode::Exclude => ("−", Tone::Danger, p.tone(Tone::Danger)),
            ModFilterMode::Off => (" ", Tone::Muted, p.faint()),
        }
    } else {
        ("?", Tone::Muted, p.faint())
    };

    let check_tip = if can_toggle {
        format!(
            "Cycle filter (+ include / − exclude / off) for {}",
            mod_row.text
        )
    } else {
        "Unrecognized modifier — cannot filter on trade2".to_owned()
    };
    let mut chip = compact_mod_toggle(
        format!("mod-check-{idx}"),
        check_label,
        check_tip,
        check_tone,
        !can_toggle,
        p,
    );
    if can_toggle {
        chip = chip
            .on_press(move |s: &mut OverlayState| s.toggle_mod(idx))
            .on_secondary_press(move |s: &mut OverlayState, _, _| s.toggle_mod_exclude(idx));
    }
    let checkbox = chip;

    let badge = mod_badge_pill(idx, mod_row, badge_label, badge_tone, p);

    let mod_text_el = text(clip_line(&mod_row.text, 54))
        .font(p.description())
        .color(text_color);
    let mod_text_el = if mod_row.text.chars().count() > 54 {
        mod_text_el.hit().help(mod_row.text.clone())
    } else {
        mod_text_el
    };
    let mut text_col = col().w_full().gap(1.0).child(mod_text_el);
    if let Some(anoint) = &mod_row.anoint_summary {
        text_col = text_col.child(
            text(format!("↳ {anoint}"))
                .font(p.meta())
                .color(p.tone(Tone::Accent)),
        );
    }

    let mut r = row()
        .key(format!("mod-row-{idx}"))
        .w_full()
        .gap(5.0)
        .py(2.0)
        .center_y()
        .child(checkbox)
        .child(badge);
    if let Some(pill) = mod_tier_pill(idx, mod_row.tier, p) {
        r = r.child(pill);
    }
    if let Some(pill) = mod_danger_pill(idx, mod_row.danger_tag, p) {
        r = r.child(pill);
    }
    r = r.child(el().grow(1.0).min_w(0.0).child(text_col));
    if !mod_row.has_value {
        let (pill_label, pill_tone, pill_tip) = match mod_row.mode {
            ModFilterMode::Exclude => ("NOT", Tone::Danger, "Excluded from matching items"),
            ModFilterMode::Include => ("Has", Tone::Accent, "Required on matching items"),
            ModFilterMode::Off => ("Fixed", Tone::Muted, "Fixed modifier (not filtered)"),
        };
        r = r.child(
            StatusPill::new(pill_label)
                .key(format!("mod-bool-{idx}"))
                .tone(pill_tone)
                .compact(true)
                .build(p)
                .help(pill_tip),
        );
    } else if mod_row.fixed_roll && mod_row.mode == ModFilterMode::Off {
        r = r.child(
            StatusPill::new("Fixed")
                .key(format!("mod-fixed-{idx}"))
                .tone(Tone::Muted)
                .compact(true)
                .build(p)
                .help("Fixed unique roll (excluded from default search)"),
        );
    } else {
        r = r
            .child(bound_input(idx, true, &mod_row.min_edit, &mod_row.text, p))
            .child(bound_input(idx, false, &mod_row.max_edit, &mod_row.text, p));
    }
    r
}

fn mod_badge_pill(
    idx: usize,
    mod_row: &ModFilterRow,
    badge_label: &'static str,
    badge_tone: Tone,
    p: Paint,
) -> El {
    if mod_row.is_origin_toggleable() {
        let origin_label = match mod_row.origin {
            bargain_parser::ModifierOrigin::Desecrated => "desecrated",
            bargain_parser::ModifierOrigin::Crafted => "crafted",
            _ => "fractured",
        };
        compact_filter_chip(
            format!("mod-origin-{idx}"),
            badge_label,
            format!(
                "Toggle {origin_label}-only search for this mod (off = matches normal explicit)"
            ),
            badge_tone,
            !mod_row.match_exact_origin,
            p,
        )
        .on_press(move |s: &mut OverlayState| s.toggle_mod_origin(idx))
    } else {
        StatusPill::new(badge_label)
            .key(format!("mod-badge-{idx}"))
            .tone(badge_tone)
            .compact(true)
            .build(p)
            .help(crate::theme::origin_badge_help(
                mod_row.origin,
                mod_row.affix_slot,
            ))
    }
}

fn mod_tier_pill(idx: usize, tier: Option<u32>, p: Paint) -> Option<El> {
    let t = tier?;
    let tone = match t {
        1 => Tone::Success,
        2 | 3 => Tone::Accent,
        _ => Tone::Muted,
    };
    Some(
        StatusPill::new(format!("T{t}"))
            .key(format!("mod-tier-{idx}"))
            .tone(tone)
            .compact(true)
            .tabular(true)
            .build(p)
            .help(format!("Modifier Tier {t} (T1 is highest)")),
    )
}

fn mod_danger_pill(
    idx: usize,
    danger_tag: Option<(&'static str, bargain_parser::WaystoneDanger)>,
    p: Paint,
) -> Option<El> {
    let (label, severity) = danger_tag?;
    let (tone, sev) = match severity {
        bargain_parser::WaystoneDanger::High => (Tone::Danger, "High"),
        bargain_parser::WaystoneDanger::Medium => (Tone::Warning, "Medium"),
    };
    Some(
        StatusPill::new(label)
            .key(format!("mod-danger-{idx}"))
            .tone(tone)
            .compact(true)
            .build(p)
            .help(format!("{sev} danger Waystone modifier: {label}")),
    )
}

fn outcome_card(state: &OverlayState, active: &ActiveCheck, has_poesessid: bool, p: Paint) -> El {
    let content = match &active.outcome {
        SearchOutcome::Waiting { delay_ms, .. } => waiting_panel(*delay_ms, p),
        SearchOutcome::ManualReady { .. } => {
            if is_pure_currency(active) {
                let ninja_url = active
                    .economy
                    .as_ref()
                    .and_then(|e| e.details_url.as_deref());
                currency_exchange_panel(ninja_url, p)
            } else {
                el()
            }
        }
        SearchOutcome::Searching { .. } => row()
            .key("outcome-searching")
            .w_full()
            .gap(8.0)
            .padding(12.0)
            .center_y()
            .child(p.pulsing_dot(Tone::Accent))
            .child(
                text("Searching GGG trade2…")
                    .font(p.strong())
                    .color(p.text()),
            ),
        SearchOutcome::Results(result) => results_panel(
            state,
            result,
            active.item_filters.collapse_sellers,
            active.item_filters.indexed_age.as_deref(),
            active.travel_status.as_ref(),
            has_poesessid,
            p,
        ),
        SearchOutcome::CloudflareChallenge { search_url: _ } => banner_panel(
            Callout::warning("cf-banner", "Cloudflare verification required (HTTP 403)")
                .description(
                    "In your browser: F12 → Network → Copy as cURL, then click Paste cURL.",
                )
                .build(p),
            Some("Open in Browser"),
            BannerMode::ImportCurlOrBrowser,
            p,
        ),
        SearchOutcome::RateLimited {
            retry_after_secs,
            browser_url: _,
        } => banner_panel(
            Callout::warning(
                "rl-banner",
                format!("Rate limited by GGG (wait {retry_after_secs}s)"),
            )
            .description("Retry shortly or open this search directly in your browser.")
            .build(p),
            Some("Open in Browser"),
            BannerMode::RetryOrBrowser,
            p,
        ),
        SearchOutcome::SessionExpired { browser_url: _ } => banner_panel(
            Callout::danger("auth-banner", "Session expired (HTTP 401)")
                .description(
                    "In your browser: F12 → Network → Copy as cURL, then click Paste cURL.",
                )
                .build(p),
            Some("Open in Browser"),
            BannerMode::ImportCurlOrBrowser,
            p,
        ),
        SearchOutcome::Failed {
            message,
            browser_url: _,
        } => banner_panel(
            Callout::danger("err-banner", "Trade search failed")
                .description(message.clone())
                .build(p),
            Some("Open in Browser"),
            BannerMode::RetryOrBrowser,
            p,
        ),
    };

    let card = col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .padding(10.0)
        .child(content);
    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn waiting_panel(delay_ms: u64, p: Paint) -> El {
    #[allow(
        clippy::cast_precision_loss,
        reason = "delay_ms is clamped to 100..=3000"
    )]
    let secs = delay_ms as f64 / 1000.0;
    col()
        .key("outcome-waiting")
        .w_full()
        .gap(10.0)
        .padding(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(p.pulsing_dot(Tone::Accent))
                .child(
                    text(format!(
                        "Searching in {secs:.1}s… adjust filters or Esc to cancel"
                    ))
                    .font(p.description())
                    .color(p.text()),
                ),
        )
        .child(
            row().w_full().gap(8.0).center_y().child(
                Button::new("Search now")
                    .key("waiting-search-now")
                    .help("Run trade2 search immediately")
                    .tone(ButtonTone::Primary)
                    .size(ButtonSize::Small)
                    .on_press(OverlayState::trigger_research)
                    .build(p),
            ),
        )
}

fn currency_exchange_panel(ninja_url: Option<&str>, p: Paint) -> El {
    let mut actions = row().w_full().gap(8.0).center_y();
    if let Some(url) = ninja_url {
        let owned = url.to_owned();
        actions = actions.child(
            Button::new("Open on poe.ninja")
                .key("currency-open-ninja")
                .help("View price history on poe.ninja")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &owned))
                .build(p),
        );
    }
    actions = actions.child(
        Button::new("Search trade2")
            .key("currency-search-trade2")
            .help("Search live listings on pathofexile.com/trade2")
            .tone(ButtonTone::Ghost)
            .size(ButtonSize::Small)
            .on_press(OverlayState::trigger_research)
            .build(p),
    );

    col()
        .key("outcome-currency-exchange")
        .w_full()
        .gap(8.0)
        .padding(6.0)
        .child(
            text("Trade currency via Ange's Currency Exchange in-game (instant market rates).")
                .font(p.description())
                .color(p.muted()),
        )
        .child(actions)
}

fn indexed_age_label(raw: Option<&str>) -> &'static str {
    match raw {
        Some("1day") => "Listed: 1d",
        Some("3days") => "Listed: 3d",
        Some("1week") => "Listed: 1w",
        _ => "Listed: Any",
    }
}

fn results_panel(
    state: &OverlayState,
    result: &PriceCheckResult,
    collapse_sellers: bool,
    indexed_age: Option<&str>,
    travel_status: Option<&TravelStatus>,
    has_poesessid: bool,
    p: Paint,
) -> El {
    let mut rows = col().w_full().gap(2.0);
    let has_any_hideout = result
        .listings
        .iter()
        .any(|l| l.hideout_token.is_some() || l.has_buyout);
    if result.listings.is_empty() {
        rows = rows.child(
            Callout::info("no-listings", "No matching listings")
                .description("Try disabling a modifier filter or lowering min rolls.")
                .build(p),
        );
    } else {
        for (idx, listing) in result.listings.iter().enumerate() {
            rows = rows.child(listing_row(
                state,
                idx,
                listing,
                travel_status,
                has_any_hideout,
                p,
            ));
        }
    }

    let scroll_style = ScrollBarStyle::from_kit(p.k).always_visible();
    let scroll_rows = scroll_style.fill_viewport(
        col()
            .key("results-scroll")
            .w_full()
            .grow(1.0)
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(rows.pr(10.0)),
    );

    let filter_chips = results_filter_chips(collapse_sellers, indexed_age, p);

    let mut panel = col().w_full().grow(1.0).min_h(0.0).gap(6.0);
    if let Some(dist) = &result.distribution {
        panel = panel.child(distribution_strip(
            state,
            dist,
            result.total,
            filter_chips,
            p,
        ));
    } else {
        panel = panel.child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text(format!("{} total matches", result.total))
                        .font(p.tabular(p.description()))
                        .color(p.muted()),
                )
                .child(spacer())
                .child(filter_chips),
        );
    }
    if let Some(banner) = travel_status_banner(travel_status, result, has_poesessid, p) {
        panel = panel.child(banner);
    }
    panel.child(scroll_rows)
}

fn results_filter_chips(collapse_sellers: bool, indexed_age: Option<&str>, p: Paint) -> El {
    row()
        .gap(4.0)
        .center_y()
        .child(
            compact_filter_chip(
                "results-collapse",
                if collapse_sellers {
                    "1/seller"
                } else {
                    "All sellers"
                },
                "Toggle collapsing duplicate listings per account",
                if collapse_sellers {
                    Tone::Accent
                } else {
                    Tone::Neutral
                },
                !collapse_sellers,
                p,
            )
            .on_press(OverlayState::toggle_collapse_sellers),
        )
        .child(
            compact_filter_chip(
                "results-indexed",
                indexed_age_label(indexed_age),
                "Cycle max listing age (Any / 1d / 3d / 1w)",
                if indexed_age.is_some() {
                    Tone::Accent
                } else {
                    Tone::Neutral
                },
                indexed_age.is_none(),
                p,
            )
            .on_press(OverlayState::cycle_indexed_age),
        )
}

fn travel_status_banner(
    travel_status: Option<&TravelStatus>,
    result: &PriceCheckResult,
    has_poesessid: bool,
    p: Paint,
) -> Option<El> {
    match travel_status {
        Some(TravelStatus::NeedsAuth { .. }) => {
            let browser_url = result.browser_url.clone();
            Some(
                col()
                    .key("hideout-needs-auth")
                    .w_full()
                    .gap(5.0)
                    .child(
                        text(match (has_poesessid, result.session_authenticated) {
                            (true, false) => "Saved POESESSID rejected by GGG (guest or expired) — sign in on pathofexile.com/trade2, Copy as cURL, then Paste cURL",
                            (true, true) => "GGG returned no hideout token for this listing — open in Browser",
                            (false, _) => "Hideout travel needs a signed-in POESESSID — Copy as cURL on pathofexile.com/trade2, then Paste cURL",
                        })
                        .font(p.meta())
                        .color(p.tone(Tone::Warning)),
                    )
                    .child(
                        row()
                            .gap(6.0)
                            .center_y()
                            .child(
                                Button::new("Paste cURL")
                                    .key("hideout-auth-curl")
                                    .help("Import POESESSID / cookies from clipboard cURL")
                                    .tone(ButtonTone::Primary)
                                    .size(ButtonSize::Small)
                                    .on_press(OverlayState::import_curl_from_clipboard)
                                    .build(p),
                            )
                            .child(
                                Button::new("Settings")
                                    .key("hideout-auth-settings")
                                    .help("Open Settings → PoE 2 Account")
                                    .tone(ButtonTone::Neutral)
                                    .size(ButtonSize::Small)
                                    .on_press(OverlayState::open_settings)
                                    .build(p),
                            )
                            .child(
                                Button::new("Browser")
                                    .key("hideout-auth-browser")
                                    .help("Open search on pathofexile.com/trade2")
                                    .tone(ButtonTone::Neutral)
                                    .size(ButtonSize::Small)
                                    .on_press_tx(move |_: &mut OverlayState, tx| {
                                        safe_open_url(tx, &browser_url);
                                    })
                                    .build(p),
                            ),
                    ),
            )
        }
        Some(TravelStatus::Failed { message, .. }) => Some(
            text(format!("Hideout failed: {}", clip_line(message, 56)))
                .font(p.meta())
                .color(p.tone(Tone::Danger)),
        ),
        _ => None,
    }
}

fn distribution_strip(
    state: &OverlayState,
    dist: &PriceDistribution,
    total: usize,
    filter_chips: El,
    p: Paint,
) -> El {
    let headline_row = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(currency_amount_el(
            state,
            &dist.currency,
            &format_amount(dist.median),
            22.0,
            p.tabular(p.headline()),
            p.text(),
            p,
        ))
        .child(text("median").font(p.meta()).color(p.muted()))
        .child(spacer())
        .child(filter_chips)
        .child(
            StatusPill::new(format!("{} / {total}", dist.count))
                .key("dist-count")
                .tone(Tone::Muted)
                .compact(true)
                .tabular(true)
                .build(p)
                .help(format!(
                    "{} priced listings in primary currency out of {total} total matches",
                    dist.count
                )),
        );
    let inner = col()
        .w_full()
        .gap(4.0)
        .padding(8.0)
        .child(headline_row)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(stat_chip(
                    state,
                    "min",
                    "Lowest fetched price",
                    &format_amount(dist.min),
                    &dist.currency,
                    p,
                ))
                .child(stat_chip(
                    state,
                    "p25",
                    "25th percentile price",
                    &format_amount(dist.p25),
                    &dist.currency,
                    p,
                ))
                .child(stat_chip(
                    state,
                    "p75",
                    "75th percentile price",
                    &format_amount(dist.p75),
                    &dist.currency,
                    p,
                ))
                .child(stat_chip(
                    state,
                    "max",
                    "Highest fetched price",
                    &format_amount(dist.max),
                    &dist.currency,
                    p,
                )),
        );

    crate::themes::themed_surface(inner, p, SurfaceLevel::Panel, p.m.radii.md)
}

fn stat_chip(
    state: &OverlayState,
    label: &str,
    tip: &'static str,
    value: &str,
    cur_id: &str,
    p: Paint,
) -> El {
    row()
        .gap(3.0)
        .center_y()
        .child(text(label).font(p.meta()).color(p.faint()).help(tip))
        .child(currency_amount_el(
            state,
            cur_id,
            value,
            14.0,
            p.tabular(p.meta()),
            p.text(),
            p,
        ))
}

fn listing_row(
    state: &OverlayState,
    idx: usize,
    listing: &TradeListing,
    travel_status: Option<&TravelStatus>,
    has_any_travel: bool,
    p: Paint,
) -> El {
    let price_cell = crate::icon_cache::currency_amount_aligned_el(
        state,
        &listing.currency,
        &format_amount(listing.amount),
        42.0,
        20.0,
        p.tabular(p.strong()),
        p.text(),
        p,
    );
    let mut left = row()
        .gap(6.0)
        .center_y()
        .child(el().w(72.0).child(price_cell));
    if listing.listed_times > 1 {
        left = left.child(
            StatusPill::new(format!("×{}", listing.listed_times))
                .key(format!("dup-{idx}"))
                .tone(Tone::Success)
                .compact(true)
                .tabular(true)
                .build(p)
                .help(format!(
                    "{} listings at this price from the same seller",
                    listing.listed_times
                )),
        );
    }

    let mut line = row()
        .key(format!("listing-{idx}"))
        .w_full()
        .gap(6.0)
        .px(6.0)
        .py(3.0)
        .radius(p.m.radii.sm)
        .center_y()
        .child(left)
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(clip_line(&listing.account_name, 28))
                    .font(p.description())
                    .color(p.muted()),
            ),
        )
        .child(
            text(compact_indexed(listing.indexed.as_deref()))
                .font(p.tabular(p.meta()))
                .color(p.faint()),
        );
    let show_hideout = listing.hideout_token.is_some() || listing.has_buyout;
    if show_hideout {
        let (btn_label, btn_tone, is_pending) = match travel_status {
            Some(TravelStatus::Pending { listing_id }) if listing_id == &listing.id => {
                ("…", ButtonTone::Neutral, true)
            }
            Some(TravelStatus::Sent { listing_id }) if listing_id == &listing.id => {
                ("Sent", ButtonTone::Primary, false)
            }
            Some(TravelStatus::Failed { listing_id, .. }) if listing_id == &listing.id => {
                ("Retry", ButtonTone::Neutral, false)
            }
            _ => ("Hideout", ButtonTone::Neutral, false),
        };
        let listing_id = listing.id.clone();
        let token_opt = listing.hideout_token.clone();
        line = line.child(
            el().w(64.0).child(
                Button::new(btn_label)
                    .key(format!("travel-{idx}"))
                    .label(format!("Travel to {} hideout", listing.account_name))
                    .help(format!(
                        "Travel to {}'s hideout via trade2 whisper",
                        listing.account_name
                    ))
                    .tone(btn_tone)
                    .size(ButtonSize::Small)
                    .disabled(is_pending)
                    .on_press(move |s: &mut OverlayState| {
                        if let Some(token) = &token_opt {
                            s.travel_to_hideout(listing_id.clone(), token.clone());
                        } else {
                            s.require_hideout_auth(listing_id.clone());
                        }
                    })
                    .build(p),
            ),
        );
    } else if has_any_travel {
        line = line.child(el().w(64.0));
    }
    if !idx.is_multiple_of(2) {
        line = line.fill(p.k.c.layer_01);
    }
    line
}

#[derive(Clone, Copy)]
enum BannerMode {
    ImportCurlOrBrowser,
    RetryOrBrowser,
}

fn banner_panel(callout: El, browser_cta: Option<&'static str>, mode: BannerMode, p: Paint) -> El {
    let show_import = matches!(mode, BannerMode::ImportCurlOrBrowser);
    let mut actions = row().w_full().gap(8.0).center_y();
    if show_import {
        actions = actions.child(
            Button::new("Paste cURL")
                .key("banner-import-curl")
                .help("Import POESESSID / cookies from clipboard cURL")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .on_press(OverlayState::import_curl_from_clipboard)
                .build(p),
        );
    }
    if let Some(label) = browser_cta {
        actions = actions.child(
            Button::new(label)
                .key("banner-browser")
                .help("Open this search on pathofexile.com/trade2")
                .tone(if show_import {
                    ButtonTone::Neutral
                } else {
                    ButtonTone::Primary
                })
                .size(ButtonSize::Small)
                .on_press_tx(OverlayState::open_in_browser)
                .build(p),
        );
    }
    match mode {
        BannerMode::ImportCurlOrBrowser => {
            actions = actions.child(
                Button::new("Settings")
                    .key("banner-settings")
                    .help("Open Settings")
                    .tone(ButtonTone::Ghost)
                    .size(ButtonSize::Small)
                    .on_press(OverlayState::open_settings)
                    .build(p),
            );
        }
        BannerMode::RetryOrBrowser => {
            actions = actions.child(
                Button::new("Retry")
                    .key("banner-retry")
                    .help("Retry this trade2 search")
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Small)
                    .on_press(OverlayState::trigger_research)
                    .build(p),
            );
        }
    }

    col().w_full().gap(10.0).child(callout).child(actions)
}
