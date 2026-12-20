//! Wayland layer-shell price-check popup built on `anomaly-rune-ui` (`DensityProfile::Vault`).

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, DensityProfile, Paint, StatusPill, SurfaceLevel, Tone,
    surface,
};
use bargain_parser::{ParsedItem, whisper_reply_templates};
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

use crate::state::{
    ActiveCheck, DefenceKind, ModFilterMode, ModFilterRow, OverlayState, PriceCheckPhase,
    SearchOutcome, TravelStatus, WhisperNotice, listing_status_label,
};
use crate::theme::{
    clip_line, compact_indexed, format_amount, origin_badge, rarity_color, safe_open_url,
    short_currency,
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
    let raw = (mod_count as f32) * 38.0 + 4.0;
    raw.clamp(72.0, 360.0)
}

/// Computes popup logical height for `mod_count` modifiers, clamped to the active monitor height.
#[must_use]
pub fn popup_height_for_mods(mod_count: usize, monitor_logical_height: Option<f32>) -> f32 {
    let desired = (470.0 + desired_mods_height(mod_count)).clamp(580.0, 860.0);
    if let Some(mon_h) = monitor_logical_height
        && mon_h.is_finite()
        && mon_h > 0.0
    {
        return desired.min((mon_h - 48.0).max(480.0));
    }
    desired
}

/// Top-level Rune view builder for the `bargain_poe2-overlay` layer-shell surface.
#[must_use]
pub fn overlay_view(state: &OverlayState, cx: &mut Cx<OverlayState>) -> El {
    let p = Paint::from_cx(cx, Some(true), DensityProfile::Vault);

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
    surface::apply(pill, p, SurfaceLevel::Overlay, p.m.radii.lg)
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
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(OverlayState::open_settings)
                .build(p),
        );
    }
    actions = actions.child(
        Button::new("Close")
            .key("status-close")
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

    surface::apply(card, p, SurfaceLevel::Overlay, p.m.radii.xl)
}

fn is_pure_currency(active: &ActiveCheck) -> bool {
    active.item.rarity == Some(bargain_parser::Rarity::Currency) && active.mods.is_empty()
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
        .child(header_bar(active, p));

    if !pure_currency {
        card = card.child(properties_and_toggles_bar(active, p));
    }
    if let Some(entry) = &active.economy {
        card = card.child(economy_card(entry, &active.primary_currency, p));
    }
    if !active.mods.is_empty() {
        card = card.child(modifiers_card(state, active, p));
    }
    card = card.child(outcome_card(active, p));

    if let Some(whisper) = &state.recent_whisper {
        card = card.child(whisper_strip(whisper, p));
    }
    card = card.child(footer_bar(state, active, p));

    surface::apply(card, p, SurfaceLevel::Overlay, p.m.radii.xl)
}

fn economy_card(entry: &EconomyEntry, primary_currency: &str, p: Paint) -> El {
    let (primary_text, secondary_text) = format_economy_price(entry, primary_currency);
    let trend_positive = entry.change_pct.unwrap_or(0.0) >= 0.0;
    let trend_tone = if trend_positive {
        Tone::Success
    } else {
        Tone::Danger
    };
    let trend_color = p.tone(trend_tone);
    let source_tone = match entry.source {
        EconomySource::PoeNinja => Tone::Accent,
        EconomySource::Poe2Scout => Tone::Success,
    };

    let mut badges = row()
        .gap(4.0)
        .center_y()
        .child(
            StatusPill::new(entry.source.label())
                .key("econ-source")
                .tone(source_tone)
                .compact(true)
                .build(p),
        )
        .child(
            StatusPill::new(clip_line(&entry.category, 16))
                .key("econ-category")
                .tone(Tone::Muted)
                .compact(true)
                .build(p),
        );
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
        badges = badges.child(text(vol_label).font(p.tabular(p.meta())).color(p.faint()));
    }

    let left = col()
        .gap(5.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(
                    text(primary_text)
                        .font(p.tabular(p.headline()))
                        .color(p.text()),
                )
                .child(
                    text(secondary_text)
                        .font(p.tabular(p.meta()))
                        .color(p.muted()),
                ),
        )
        .child(badges);

    let mut right = row().gap(8.0).center_y();
    if entry.sparkline.len() >= 2 {
        let shape = build_sparkline_shape(&entry.sparkline, 86.0, 26.0, trend_color);
        right = right.child(el().size(86.0, 26.0).child(canvas(shape)));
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
    surface::apply(inner, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn format_economy_price(entry: &EconomyEntry, primary_currency: &str) -> (String, String) {
    if entry.divine_value >= 0.8 {
        let secondary = if entry.chaos_value > 0.0 && entry.exalted_value > 0.0 {
            format!(
                "≈ {} c · {} ex",
                format_compact_count(entry.chaos_value),
                format_compact_count(entry.exalted_value)
            )
        } else {
            String::new()
        };
        (
            format!("{} div", format_amount(entry.divine_value)),
            secondary,
        )
    } else if primary_currency == "chaos" && entry.chaos_value > 0.0 {
        let secondary = if entry.exalted_value > 0.0 {
            format!(
                "≈ {} ex · {} div",
                format_amount(entry.exalted_value),
                format_small_div(entry.divine_value)
            )
        } else {
            String::new()
        };
        (format!("{} c", format_amount(entry.chaos_value)), secondary)
    } else {
        let secondary = if entry.chaos_value > 0.0 {
            format!(
                "≈ {} c · {} div",
                format_amount(entry.chaos_value),
                format_small_div(entry.divine_value)
            )
        } else {
            String::new()
        };
        (
            format!("{} ex", format_amount(entry.exalted_value)),
            secondary,
        )
    }
}

fn format_small_div(val: f64) -> String {
    if val >= 0.1 {
        format!("{val:.2}")
    } else {
        format!("{val:.3}")
    }
}

fn format_compact_count(val: f64) -> String {
    if val >= 1_000_000.0 {
        format!("{:.1}M", val / 1_000_000.0)
    } else if val >= 1_000.0 {
        format!("{:.1}k", val / 1_000.0)
    } else {
        format_amount(val)
    }
}

fn build_sparkline_shape(points: &[f64], width: f32, height: f32, color: Color) -> Shape {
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
                        .build(p),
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
                        .tone(ButtonTone::GhostMuted)
                        .size(ButtonSize::Small)
                        .on_press(OverlayState::dismiss_whisper)
                        .build(p),
                ),
        )
        .child(
            text(clip_line(&whisper.message, 58))
                .font(p.description())
                .color(p.muted()),
        )
        .child(actions);

    surface::apply(inner, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn header_bar(active: &ActiveCheck, p: Paint) -> El {
    let item = &active.item;
    let f = &active.item_filters;
    let pure_currency = is_pure_currency(active);
    let title_color = rarity_color(p, item.rarity);
    let primary_title = item
        .name
        .as_deref()
        .or(item.base_type.as_deref())
        .unwrap_or(item.item_class.as_str());
    let has_distinct_name = item.name.is_some() && item.base_type.is_some();
    let show_base_toggle = !pure_currency && item.base_type.is_some();
    let subtitle = match (item.name.as_deref(), item.base_type.as_deref()) {
        (Some(_), Some(base)) => base.to_owned(),
        _ => item.item_class.clone(),
    };

    let base_checkbox = || {
        Button::new(if f.match_base_type { "✓" } else { " " })
            .key("toggle-base")
            .label("Match exact base type")
            .tone(if f.match_base_type {
                ButtonTone::Primary
            } else {
                ButtonTone::Neutral
            })
            .size(ButtonSize::Small)
            .on_press(OverlayState::toggle_base_type)
            .build(p)
    };

    let meta = header_meta_pills(item, f, p);

    let mut title_row = row().w_full().gap(6.0).center_y();
    if show_base_toggle && !has_distinct_name {
        title_row = title_row.child(base_checkbox());
    }
    title_row = title_row
        .child(
            text(clip_line(primary_title, 34))
                .font(p.strong())
                .color(title_color),
        )
        .child(spacer())
        .child(
            Button::new("Settings")
                .key("popup-settings")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press(OverlayState::open_settings)
                .build(p),
        )
        .child(close_button(p));

    let mut sub_row = row().w_full().gap(6.0).center_y();
    if show_base_toggle && has_distinct_name {
        sub_row = sub_row.child(base_checkbox());
    }
    sub_row = sub_row
        .child(text(clip_line(&subtitle, 28)).font(p.description()).color(
            if show_base_toggle && f.match_base_type {
                p.text()
            } else {
                p.muted()
            },
        ))
        .child(spacer())
        .child(meta);

    let panel = col()
        .w_full()
        .gap(4.0)
        .padding(10.0)
        .child(title_row)
        .child(sub_row);

    surface::apply(panel, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn header_meta_pills(item: &ParsedItem, f: &crate::state::ItemFilterToggles, p: Paint) -> El {
    let mut meta = row().gap(4.0).center_y();
    if let Some(ilvl) = item.item_level {
        let ilvl_label = if f.match_ilvl {
            format!("✓ ilvl {ilvl}")
        } else {
            format!("ilvl {ilvl}")
        };
        meta = meta.child(
            Button::new(ilvl_label)
                .key("toggle-ilvl")
                .label("Toggle minimum item level filter")
                .tone(if f.match_ilvl {
                    ButtonTone::Primary
                } else {
                    ButtonTone::Neutral
                })
                .size(ButtonSize::Small)
                .on_press(OverlayState::toggle_ilvl)
                .build(p),
        );
    }
    if let Some(quality) = item.quality
        && quality > 0
    {
        meta = meta.child(
            StatusPill::new(format!("Q+{quality}%"))
                .key("pill-qual")
                .tone(Tone::Success)
                .compact(true)
                .tabular(true)
                .build(p),
        );
    }
    if item.flags.corrupted {
        let corrupt_label = if f.match_corrupted {
            "✓ Corrupted"
        } else {
            "Corrupted"
        };
        meta = meta.child(
            Button::new(corrupt_label)
                .key("toggle-corrupt")
                .label("Toggle corrupted filter")
                .tone(if f.match_corrupted {
                    ButtonTone::Danger
                } else {
                    ButtonTone::Neutral
                })
                .size(ButtonSize::Small)
                .on_press(OverlayState::toggle_corrupted)
                .build(p),
        );
    }
    meta
}

fn defence_chip(
    key: &'static str,
    label: &'static str,
    value: u32,
    mode: ModFilterMode,
    kind: DefenceKind,
    p: Paint,
) -> El {
    let (chip_label, tone) = match mode {
        ModFilterMode::Include => (format!("+ {label} {value}"), ButtonTone::Primary),
        ModFilterMode::Exclude => (format!("− {label} {value}"), ButtonTone::Danger),
        ModFilterMode::Off => (
            format!("{label} {value}"),
            if value > 0 {
                ButtonTone::Neutral
            } else {
                ButtonTone::GhostMuted
            },
        ),
    };
    el().on_secondary_press(move |s: &mut OverlayState, _, _| s.exclude_defence(kind))
        .child(
            Button::new(chip_label)
                .key(key)
                .label(format!(
                    "Cycle {label} filter (+ min / off / − max 0); right-click to exclude"
                ))
                .tone(tone)
                .size(ButtonSize::Small)
                .on_press(move |s: &mut OverlayState| s.cycle_defence(kind))
                .build(p),
        )
}

fn properties_and_toggles_bar(active: &ActiveCheck, p: Paint) -> El {
    let item = &active.item;
    let f = &active.item_filters;
    let is_armour_like = item
        .category
        .is_some_and(bargain_parser::ItemCategory::is_armour_or_shield)
        || item.armour.armour.is_some()
        || item.armour.evasion.is_some()
        || item.armour.energy_shield.is_some();

    let left = if is_armour_like {
        defence_chips_row(item, f, p)
    } else if let Some(dps) = item.weapon.total_dps() {
        let lbl = if f.match_dps {
            format!("+ DPS {dps:.0}")
        } else {
            format!("DPS {dps:.0}")
        };
        row().gap(4.0).center_y().child(
            Button::new(lbl)
                .key("def-dps")
                .tone(if f.match_dps {
                    ButtonTone::Primary
                } else {
                    ButtonTone::Neutral
                })
                .size(ButtonSize::Small)
                .on_press(OverlayState::toggle_dps)
                .build(p),
        )
    } else {
        row().child(
            text(clip_line(&format_item_summary(item), 36))
                .font(p.tabular(p.description()))
                .color(p.muted()),
        )
    };

    let status_lbl = listing_status_label(&f.listing_status);
    let status_btn = Button::new(status_lbl)
        .key("toggle-listing-status")
        .label("Cycle listing status (Instant / All Online / Online / Any)")
        .tone(if f.listing_status == "securable" {
            ButtonTone::Primary
        } else {
            ButtonTone::Neutral
        })
        .size(ButtonSize::Small)
        .on_press(OverlayState::cycle_listing_status)
        .build(p);

    row()
        .w_full()
        .gap(8.0)
        .px(2.0)
        .center_y()
        .child(left)
        .child(spacer())
        .child(status_btn)
}

fn defence_chips_row(item: &ParsedItem, f: &crate::state::ItemFilterToggles, p: Paint) -> El {
    let mut chips = row()
        .gap(4.0)
        .center_y()
        .child(defence_chip(
            "def-ar",
            "AR",
            item.armour.armour.unwrap_or(0),
            f.armour_mode,
            DefenceKind::Armour,
            p,
        ))
        .child(defence_chip(
            "def-ev",
            "EV",
            item.armour.evasion.unwrap_or(0),
            f.evasion_mode,
            DefenceKind::Evasion,
            p,
        ))
        .child(defence_chip(
            "def-es",
            "ES",
            item.armour.energy_shield.unwrap_or(0),
            f.energy_shield_mode,
            DefenceKind::EnergyShield,
            p,
        ));
    if let Some(spirit) = item.armour.spirit {
        let lbl = if f.match_spirit {
            format!("+ Spirit {spirit}")
        } else {
            format!("Spirit {spirit}")
        };
        chips = chips.child(
            Button::new(lbl)
                .key("def-spirit")
                .tone(if f.match_spirit {
                    ButtonTone::Primary
                } else {
                    ButtonTone::Neutral
                })
                .size(ButtonSize::Small)
                .on_press(OverlayState::toggle_spirit)
                .build(p),
        );
    }
    chips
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

    let economy_reserve = if active.economy.is_some() { 110.0 } else { 0.0 };
    let max_mods_h = (state.popup_height - 440.0 - economy_reserve).clamp(110.0, 360.0);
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

    let panel = col()
        .w_full()
        .gap(6.0)
        .padding(10.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(p.section_label(&section_title))
                .child(spacer())
                .child(
                    Button::new("Search")
                        .key("mod-search")
                        .tone(ButtonTone::Primary)
                        .size(ButtonSize::Small)
                        .on_press(OverlayState::trigger_research)
                        .build(p),
                ),
        )
        .child(scroll_list);

    surface::apply(panel, p, SurfaceLevel::Card, p.m.radii.lg)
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

    field.hit().on_press(OverlayState::request_keys).on_wheel(
        move |s: &mut OverlayState, e: rune::WheelEvent, _| {
            let raw = e.ticks.unwrap_or_else(|| e.unrouted_dy.unwrap_or(e.dy));
            if raw.abs() < 0.01 {
                return false;
            }
            let dir = if raw > 0.0 { 1 } else { -1 };
            let mult = if e.mods.shift { 5 } else { 1 };
            s.step_mod_bound(idx, is_min, dir * mult);
            true
        },
    )
}

fn mod_filter_row(idx: usize, mod_row: &ModFilterRow, p: Paint) -> El {
    let (badge_label, badge_tone) = origin_badge(mod_row.origin);
    let can_toggle = mod_row.stat_id.is_some();
    let (check_label, check_tone, text_color) = if can_toggle {
        match mod_row.mode {
            ModFilterMode::Include => ("+", ButtonTone::Primary, p.text()),
            ModFilterMode::Exclude => ("−", ButtonTone::Danger, p.tone(Tone::Danger)),
            ModFilterMode::Off => (" ", ButtonTone::Neutral, p.faint()),
        }
    } else {
        ("?", ButtonTone::Neutral, p.faint())
    };

    let checkbox = el()
        .on_secondary_press(move |s: &mut OverlayState, _, _| s.toggle_mod_exclude(idx))
        .child(
            Button::new(check_label)
                .key(format!("mod-check-{idx}"))
                .label(format!(
                    "Cycle filter (+ include / − exclude / off) for {}",
                    mod_row.text
                ))
                .tone(check_tone)
                .size(ButtonSize::Small)
                .disabled(!can_toggle)
                .on_press(move |s: &mut OverlayState| s.toggle_mod(idx))
                .build(p),
        );

    let badge = StatusPill::new(badge_label)
        .key(format!("mod-badge-{idx}"))
        .tone(badge_tone)
        .compact(true)
        .build(p);

    let mut r = row()
        .key(format!("mod-row-{idx}"))
        .w_full()
        .gap(5.0)
        .py(2.0)
        .center_y()
        .child(checkbox)
        .child(badge)
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(clip_line(&mod_row.text, 40))
                    .font(p.description())
                    .color(text_color),
            ),
        );
    if !mod_row.has_value {
        let (pill_label, pill_tone) = match mod_row.mode {
            ModFilterMode::Exclude => ("NOT", Tone::Danger),
            ModFilterMode::Include => ("Has", Tone::Accent),
            ModFilterMode::Off => ("Fixed", Tone::Muted),
        };
        r = r.child(
            StatusPill::new(pill_label)
                .key(format!("mod-bool-{idx}"))
                .tone(pill_tone)
                .compact(true)
                .build(p),
        );
    } else if mod_row.fixed_roll && mod_row.mode == ModFilterMode::Off {
        r = r.child(
            StatusPill::new("Fixed")
                .key(format!("mod-fixed-{idx}"))
                .tone(Tone::Muted)
                .compact(true)
                .build(p),
        );
    } else {
        r = r
            .child(bound_input(idx, true, &mod_row.min_edit, &mod_row.text, p))
            .child(bound_input(idx, false, &mod_row.max_edit, &mod_row.text, p));
    }
    r
}

fn outcome_card(active: &ActiveCheck, p: Paint) -> El {
    let content = match &active.outcome {
        SearchOutcome::Waiting { delay_ms, .. } => waiting_panel(*delay_ms, p),
        SearchOutcome::ManualReady { browser_url } => {
            if is_pure_currency(active) {
                let ninja_url = active
                    .economy
                    .as_ref()
                    .and_then(|e| e.details_url.as_deref());
                currency_exchange_panel(ninja_url, p)
            } else {
                manual_ready_panel(browser_url, p)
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
        SearchOutcome::Results(result) => results_panel(result, active.travel_status.as_ref(), p),
        SearchOutcome::CloudflareChallenge { search_url } => banner_panel(
            Callout::warning("cf-banner", "Cloudflare verification required (HTTP 403)")
                .description(
                    "In your browser: F12 → Network → Copy as cURL, then click Paste cURL.",
                )
                .build(p),
            Some(("Open in Browser", search_url.clone())),
            BannerMode::ImportCurlOrBrowser,
            p,
        ),
        SearchOutcome::RateLimited {
            retry_after_secs,
            browser_url,
        } => banner_panel(
            Callout::warning(
                "rl-banner",
                format!("Rate limited by GGG (wait {retry_after_secs}s)"),
            )
            .description("Retry shortly or open this search directly in your browser.")
            .build(p),
            Some(("Open in Browser", browser_url.clone())),
            BannerMode::RetryOrBrowser,
            p,
        ),
        SearchOutcome::SessionExpired { browser_url } => banner_panel(
            Callout::danger("auth-banner", "Session expired (HTTP 401)")
                .description(
                    "In your browser: F12 → Network → Copy as cURL, then click Paste cURL.",
                )
                .build(p),
            Some(("Open in Browser", browser_url.clone())),
            BannerMode::ImportCurlOrBrowser,
            p,
        ),
        SearchOutcome::Failed {
            message,
            browser_url,
        } => banner_panel(
            Callout::danger("err-banner", "Trade search failed")
                .description(message.clone())
                .build(p),
            Some(("Open in Browser", browser_url.clone())),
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
    surface::apply(card, p, SurfaceLevel::Card, p.m.radii.lg)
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
                    .tone(ButtonTone::Primary)
                    .size(ButtonSize::Small)
                    .on_press(OverlayState::trigger_research)
                    .build(p),
            ),
        )
}

fn manual_ready_panel(browser_url: &str, p: Paint) -> El {
    let url = browser_url.to_owned();
    col()
        .key("outcome-manual-ready")
        .w_full()
        .gap(10.0)
        .padding(8.0)
        .child(
            text("Adjust filters above, then click Search.")
                .font(p.description())
                .color(p.muted()),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    Button::new("Search")
                        .key("manual-search")
                        .tone(ButtonTone::Primary)
                        .size(ButtonSize::Small)
                        .on_press(OverlayState::trigger_research)
                        .build(p),
                )
                .child(
                    Button::new("Open in Browser")
                        .key("manual-browser")
                        .tone(ButtonTone::Neutral)
                        .size(ButtonSize::Small)
                        .on_press_tx(move |_: &mut OverlayState, tx| {
                            safe_open_url(tx, &url);
                        })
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
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &owned))
                .build(p),
        );
    }
    actions = actions.child(
        Button::new("Search trade2")
            .key("currency-search-trade2")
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

fn results_panel(result: &PriceCheckResult, travel_status: Option<&TravelStatus>, p: Paint) -> El {
    let mut rows = col().w_full().gap(2.0);
    let has_any_travel = result.listings.iter().any(|l| l.hideout_token.is_some());
    if result.listings.is_empty() {
        rows = rows.child(
            Callout::info("no-listings", "No matching listings")
                .description("Try disabling a modifier filter or lowering min rolls.")
                .build(p),
        );
    } else {
        for (idx, listing) in result.listings.iter().enumerate() {
            rows = rows.child(listing_row(idx, listing, travel_status, has_any_travel, p));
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

    let mut panel = col().w_full().grow(1.0).min_h(0.0).gap(6.0);
    if let Some(dist) = &result.distribution {
        panel = panel.child(distribution_strip(dist, result.total, p));
    } else {
        panel = panel.child(
            text(format!("{} total matches", result.total))
                .font(p.tabular(p.description()))
                .color(p.muted()),
        );
    }
    if let Some(TravelStatus::Failed { message, .. }) = travel_status {
        panel = panel.child(
            text(format!("Travel failed: {}", clip_line(message, 56)))
                .font(p.meta())
                .color(p.tone(Tone::Danger)),
        );
    }
    panel.child(scroll_rows)
}

fn distribution_strip(dist: &PriceDistribution, total: usize, p: Paint) -> El {
    let cur = short_currency(&dist.currency);
    let inner = col()
        .w_full()
        .gap(4.0)
        .padding(8.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text(format!("{} {cur}", format_amount(dist.median)))
                        .font(p.tabular(p.headline()))
                        .color(p.text()),
                )
                .child(text("median").font(p.meta()).color(p.muted()))
                .child(spacer())
                .child(
                    StatusPill::new(format!("{} / {total} listings", dist.count))
                        .key("dist-count")
                        .tone(Tone::Muted)
                        .compact(true)
                        .tabular(true)
                        .build(p),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(stat_chip("min", &format_amount(dist.min), cur, p))
                .child(stat_chip("p25", &format_amount(dist.p25), cur, p))
                .child(stat_chip("p75", &format_amount(dist.p75), cur, p))
                .child(stat_chip("max", &format_amount(dist.max), cur, p)),
        );

    surface::apply(inner, p, SurfaceLevel::Panel, p.m.radii.md)
}

fn stat_chip(label: &str, value: &str, cur: &str, p: Paint) -> El {
    row()
        .gap(3.0)
        .center_y()
        .child(text(label).font(p.meta()).color(p.faint()))
        .child(
            text(format!("{value} {cur}"))
                .font(p.tabular(p.meta()))
                .color(p.text()),
        )
}

fn listing_row(
    idx: usize,
    listing: &TradeListing,
    travel_status: Option<&TravelStatus>,
    has_any_travel: bool,
    p: Paint,
) -> El {
    let cur = short_currency(&listing.currency);
    let price_str = format!("{} {cur}", format_amount(listing.amount));

    let mut left = row().gap(6.0).center_y().child(
        el().w(68.0)
            .child(text(price_str).font(p.tabular(p.strong())).color(p.text())),
    );
    if listing.listed_times > 1 {
        left = left.child(
            StatusPill::new(format!("×{}", listing.listed_times))
                .key(format!("dup-{idx}"))
                .tone(Tone::Success)
                .compact(true)
                .tabular(true)
                .build(p),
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
                text(clip_line(&listing.account_name, 18))
                    .font(p.description())
                    .color(p.muted()),
            ),
        )
        .child(
            text(compact_indexed(listing.indexed.as_deref()))
                .font(p.tabular(p.meta()))
                .color(p.faint()),
        );
    if let Some(token) = &listing.hideout_token {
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
            _ => ("Travel", ButtonTone::Ghost, false),
        };
        let listing_id = listing.id.clone();
        let token_owned = token.clone();
        line = line.child(
            el().w(54.0).child(
                Button::new(btn_label)
                    .key(format!("travel-{idx}"))
                    .label(format!("Travel to {} hideout", listing.account_name))
                    .tone(btn_tone)
                    .size(ButtonSize::Small)
                    .disabled(is_pending)
                    .on_press(move |s: &mut OverlayState| {
                        s.travel_to_hideout(listing_id.clone(), token_owned.clone());
                    })
                    .build(p),
            ),
        );
    } else if has_any_travel {
        line = line.child(el().w(54.0));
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

fn banner_panel(
    callout: El,
    browser_cta: Option<(&'static str, String)>,
    mode: BannerMode,
    p: Paint,
) -> El {
    let show_import = matches!(mode, BannerMode::ImportCurlOrBrowser);
    let mut actions = row().w_full().gap(8.0).center_y();
    if show_import {
        actions = actions.child(
            Button::new("Paste cURL")
                .key("banner-import-curl")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .on_press(OverlayState::import_curl_from_clipboard)
                .build(p),
        );
    }
    if let Some((label, url)) = browser_cta {
        actions = actions.child(
            Button::new(label)
                .key("banner-browser")
                .tone(if show_import {
                    ButtonTone::Neutral
                } else {
                    ButtonTone::Primary
                })
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &url))
                .build(p),
        );
    }
    match mode {
        BannerMode::ImportCurlOrBrowser => {
            actions = actions.child(
                Button::new("Settings")
                    .key("banner-settings")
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
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Small)
                    .on_press(OverlayState::trigger_research)
                    .build(p),
            );
        }
    }

    col().w_full().gap(10.0).child(callout).child(actions)
}

fn footer_bar(state: &OverlayState, active: &ActiveCheck, p: Paint) -> El {
    let browser_url = active.outcome.browser_url().to_owned();
    let hide_research =
        is_pure_currency(active) && matches!(active.outcome, SearchOutcome::ManualReady { .. });
    let timing = match active.search_ms {
        Some(ms) => format!("{} · {}ms+{ms}ms", active.league, active.copy_ms),
        None => format!("{} · {}ms", active.league, active.copy_ms),
    };

    let mut bar = row().w_full().gap(6.0).center_y();
    bar = bar.child(
        Button::new("Open in Browser")
            .key("footer-browser")
            .tone(ButtonTone::Neutral)
            .size(ButtonSize::Small)
            .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &browser_url))
            .build(p),
    );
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

fn close_button(p: Paint) -> El {
    Button::new("×")
        .key("popup-close")
        .label("Close overlay")
        .tone(ButtonTone::GhostMuted)
        .size(ButtonSize::Small)
        .on_press(OverlayState::dismiss)
        .build(p)
}

fn format_item_summary(item: &ParsedItem) -> String {
    let mut parts = Vec::new();
    if let Some(dps) = item.weapon.total_dps() {
        parts.push(format!("DPS {dps:.0}"));
    }
    if let Some(ar) = item.armour.armour {
        parts.push(format!("AR {ar}"));
    }
    if let Some(ev) = item.armour.evasion {
        parts.push(format!("EV {ev}"));
    }
    if let Some(es) = item.armour.energy_shield {
        parts.push(format!("ES {es}"));
    }
    if let Some(spirit) = item.armour.spirit {
        parts.push(format!("Spirit {spirit}"));
    }
    if let Some(tier) = item.waystone.tier {
        parts.push(format!("Waystone T{tier}"));
    }
    if let Some(lvl) = item.gem.level {
        parts.push(format!("Gem L{lvl}"));
    }
    if parts.is_empty() {
        item.item_class.clone()
    } else {
        parts.join(" · ")
    }
}
