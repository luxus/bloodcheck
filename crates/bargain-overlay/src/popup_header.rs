//! Popup header bar, inline `Base`/`ilvl`/`Req`/`Corrupted` selectors, and defence chips.

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, Paint, StatusPill, SurfaceLevel, Tone, surface,
};
use bargain_parser::{ParsedItem, Rarity, WaystoneDanger};
use bargain_trade::{craft_of_exile_poe2_url, poe2db_url, poe2wiki_url};
use rune::{El, col, edit_access_opt, el, row, spacer, text, text_input};

use crate::filter_state::{
    CorruptedFilter, RarityFilter, allowed_non_unique_rarities, effective_rarity_filter,
};
use crate::state::{
    ActiveCheck, ItemFilterToggles, ModFilterMode, ModFilterRow, NumericFilterField,
    NumericFilterKind, OverlayState,
};
use crate::theme::{
    clip_line, compact_filter_chip, compact_mod_toggle, format_amount, rarity_color,
    rarity_filter_chip, safe_open_url,
};

/// Returns `true` when the active item is pure stackable currency with no modifiers.
#[must_use]
pub fn is_pure_currency(active: &ActiveCheck) -> bool {
    active.item.rarity == Some(bargain_parser::Rarity::Currency) && active.mods.is_empty()
}

const fn numeric_filter_full_name(kind: NumericFilterKind) -> &'static str {
    match kind {
        NumericFilterKind::Ilvl => "Item Level (ilvl)",
        NumericFilterKind::ReqLevel => "Required Level",
        NumericFilterKind::Armour => "Armour (Q20)",
        NumericFilterKind::Evasion => "Evasion Rating (Q20)",
        NumericFilterKind::EnergyShield => "Energy Shield (Q20)",
        NumericFilterKind::TotalDps => "Total DPS (Q20)",
        NumericFilterKind::PhysDps => "Physical DPS (Q20)",
        NumericFilterKind::EleDps => "Elemental DPS",
        NumericFilterKind::Aps => "Attacks per Second (APS)",
        NumericFilterKind::Crit => "Critical Hit Chance (%)",
        NumericFilterKind::ReloadTime => "Reload Time (s, lower is better)",
        NumericFilterKind::Block => "Block Chance (%)",
        NumericFilterKind::RuneSockets => "Augment / Rune Sockets",
        NumericFilterKind::MapTier => "Waystone Tier",
        NumericFilterKind::MapPacksize => "Waystone Monster Pack Size (%)",
        NumericFilterKind::MapIir => "Waystone Item Rarity (%)",
        NumericFilterKind::MapRevives => "Waystone Revives Available",
    }
}

/// Renders the compact close (`×`) button shared by popup headers.
#[must_use]
pub fn close_button(p: Paint) -> El {
    Button::new("×")
        .key("popup-close")
        .label("Close overlay")
        .help("Close overlay (Esc)")
        .tone(ButtonTone::GhostMuted)
        .size(ButtonSize::Small)
        .on_press(OverlayState::dismiss)
        .build(p)
}

/// Renders the top item header with inline `Base`, `Wiki`/`poe2db`/`CoE`, `ilvl`, `Req`, and `Corrupted` controls.
#[must_use]
pub fn header_bar(state: &OverlayState, active: &ActiveCheck, p: Paint) -> El {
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

    let has_fractured_mods = active
        .mods
        .iter()
        .any(ModFilterRow::is_fractured_toggleable);
    let fractured_chip = has_fractured_mods.then(|| {
        active
            .mods
            .iter()
            .any(|m| m.is_fractured_toggleable() && m.match_exact_origin)
    });

    let title_row = header_title_row(
        state,
        active,
        pure_currency,
        primary_title,
        title_color,
        show_base_toggle && !has_distinct_name,
        fractured_chip,
        p,
    );
    let sub_row = header_sub_row(
        item,
        f,
        pure_currency,
        show_base_toggle && has_distinct_name,
        &subtitle,
        fractured_chip,
        p,
    );

    let item_icon = active
        .economy
        .as_ref()
        .and_then(|e| e.icon_url.as_deref())
        .and_then(|u| state.icons.pixels(u));
    let text_col = col().gap(5.0).child(title_row).child(sub_row);
    let panel = if let Some(img) = crate::icon_cache::icon_el_help(item_icon, 42.0, primary_title) {
        let icon_frame = crate::themes::themed_surface(
            el().size(48.0, 48.0)
                .min_w(48.0)
                .min_h(48.0)
                .center()
                .child(img),
            p,
            SurfaceLevel::Panel,
            p.m.radii.md,
        );
        row()
            .w_full()
            .gap(10.0)
            .padding(10.0)
            .center_y()
            .child(icon_frame)
            .child(text_col.grow(1.0).min_w(0.0))
    } else {
        text_col.w_full().padding(10.0)
    };

    crate::themes::themed_surface(panel, p, SurfaceLevel::Card, p.m.radii.lg)
}

#[allow(
    clippy::too_many_arguments,
    reason = "sub-row helper takes header toggle flags without wrapper allocation"
)]
fn header_sub_row(
    item: &ParsedItem,
    f: &ItemFilterToggles,
    pure_currency: bool,
    show_base_checkbox: bool,
    subtitle: &str,
    fractured_chip: Option<bool>,
    p: Paint,
) -> El {
    let mut level_chips = row().gap(4.0).center_y();
    if item.item_level.is_some() {
        level_chips = level_chips.child(level_range_chip(
            "lvl-ilvl",
            "ilvl",
            &f.ilvl,
            NumericFilterKind::Ilvl,
            p,
        ));
    }
    if item.requirements.level.is_some() {
        level_chips = level_chips.child(level_range_chip(
            "lvl-req",
            "Req",
            &f.req_lvl,
            NumericFilterKind::ReqLevel,
            p,
        ));
    }

    let mut sub_row = row().w_full().gap(6.0).center_y();
    if show_base_checkbox {
        sub_row = sub_row.child(
            compact_mod_toggle(
                "toggle-base",
                if f.match_base_type { "✓" } else { " " },
                "Match exact base type on trade2 (off = any base in item class)",
                if f.match_base_type {
                    Tone::Accent
                } else {
                    Tone::Muted
                },
                false,
                p,
            )
            .on_press(OverlayState::toggle_base_type),
        );
    }
    sub_row = sub_row.child(text(clip_line(subtitle, 34)).font(p.description()).color(
        if !pure_currency && item.base_type.is_some() && f.match_base_type {
            p.text()
        } else {
            p.muted()
        },
    ));
    if item.flags.corrupted || (!pure_currency && item.is_modifiable()) {
        let (corrupt_label, tone, quiet) = match f.corrupted_filter {
            CorruptedFilter::Yes => ("✓ Corrupted", Tone::Danger, false),
            CorruptedFilter::No => ("✕ Uncorrupted", Tone::Success, false),
            CorruptedFilter::Any => ("Corrupted", Tone::Neutral, !item.flags.corrupted),
        };
        sub_row = sub_row.child(
            compact_filter_chip(
                "toggle-corrupt",
                corrupt_label,
                "Cycle Corrupted filter (Any / Corrupted / Uncorrupted)",
                tone,
                quiet,
                p,
            )
            .on_press(OverlayState::cycle_corrupted_filter),
        );
    }
    if let Some(active_frac) = fractured_chip {
        let frac_label = if active_frac {
            "✓ Fractured"
        } else {
            "Fractured"
        };
        sub_row = sub_row.child(
            compact_filter_chip(
                "toggle-fractured",
                frac_label,
                "Toggle fractured-only search (for crafting bases)",
                Tone::Warning,
                !active_frac,
                p,
            )
            .on_press(OverlayState::toggle_all_fractured),
        );
    }
    sub_row.child(spacer()).child(level_chips)
}

#[allow(
    clippy::too_many_arguments,
    reason = "title row takes header layout context without wrapper allocation"
)]
fn header_title_row(
    state: &OverlayState,
    active: &ActiveCheck,
    pure_currency: bool,
    primary_title: &str,
    title_color: rune::Color,
    show_base_inline: bool,
    _fractured_chip: Option<bool>,
    p: Paint,
) -> El {
    let item = &active.item;
    let f = &active.item_filters;
    let mut title_row = row().w_full().gap(5.0).center_y();
    if show_base_inline {
        title_row = title_row.child(
            compact_mod_toggle(
                "toggle-base",
                if f.match_base_type { "✓" } else { " " },
                "Match exact base type on trade2 (off = any base in item class)",
                if f.match_base_type {
                    Tone::Accent
                } else {
                    Tone::Muted
                },
                false,
                p,
            )
            .on_press(OverlayState::toggle_base_type),
        );
    }
    title_row = title_row.child(
        text(clip_line(primary_title, 34))
            .font(p.strong())
            .color(title_color),
    );
    if let Some(quality) = item.quality
        && quality > 0
    {
        title_row = title_row.child(
            StatusPill::new(format!("Q+{quality}%"))
                .key("pill-qual")
                .tone(Tone::Success)
                .compact(true)
                .tabular(true)
                .build(p)
                .help(format!("Item Quality: +{quality}%")),
        );
    } else if f.q20_normalized {
        title_row = title_row.child(
            StatusPill::new("Q20")
                .key("pill-q20")
                .tone(Tone::Muted)
                .compact(true)
                .build(p)
                .help("Stats normalized to 20% quality for comparison"),
        );
    }
    title_row = title_row.child(spacer());

    let lookup_name = item.name.as_deref().or(item.base_type.as_deref());
    let link_btn = |key: &'static str, lbl: &'static str, tip: &'static str, url: String| {
        Button::new(lbl)
            .key(key)
            .label(tip)
            .help(tip)
            .tone(ButtonTone::GhostMuted)
            .size(ButtonSize::Small)
            .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &url))
            .build(p)
    };
    if state.show_wiki_link
        && let Some(name) = lookup_name
    {
        title_row = title_row.child(link_btn(
            "header-wiki",
            "Wiki",
            "Open item on poe2wiki.net",
            poe2wiki_url(name),
        ));
    }
    if state.show_poe2db_link
        && let Some(name) = lookup_name
    {
        title_row = title_row.child(link_btn(
            "header-poe2db",
            "db",
            "Search item on poe2db.tw",
            poe2db_url(name),
        ));
    }
    if state.show_coe_link && !pure_currency && !active.raw_text.trim().is_empty() {
        title_row = title_row.child(link_btn(
            "header-coe",
            "CoE",
            "Open item in Craft of Exile (PoE 2)",
            craft_of_exile_poe2_url(&active.raw_text),
        ));
    }
    title_row
        .child(
            Button::new("Settings")
                .key("popup-settings")
                .label("Open Settings")
                .help("Open Settings")
                .tone(ButtonTone::GhostMuted)
                .size(ButtonSize::Small)
                .on_press(OverlayState::open_settings)
                .build(p),
        )
        .child(close_button(p))
}

/// Renders the interactive `AR`/`EV`/`ES`/`Block`/`DPS`/`Waystone`/`Sockets` strip and rarity chips.
#[must_use]
pub fn properties_and_toggles_bar(active: &ActiveCheck, p: Paint) -> Option<El> {
    let item = &active.item;
    let f = &active.item_filters;
    let is_armour_like = item
        .category
        .is_some_and(bargain_parser::ItemCategory::is_armour_or_shield)
        || item.armour.armour.is_some()
        || item.armour.evasion.is_some()
        || item.armour.energy_shield.is_some()
        || item.armour.block_chance.is_some();
    let is_weapon = item.weapon.total_dps().is_some()
        || item.weapon.attacks_per_second.is_some()
        || item.weapon.crit_chance.is_some()
        || item.weapon.reload_time.is_some();
    let is_waystone = item.waystone.tier.is_some();
    let has_sockets = item.augment_sockets.is_some_and(|n| n > 0);

    let has_any = is_armour_like
        || is_weapon
        || is_waystone
        || has_sockets
        || item.armour.spirit.is_some()
        || item.gem.level.is_some();
    let show_rarity = matches!(
        item.rarity,
        Some(Rarity::Normal | Rarity::Magic | Rarity::Rare)
    );
    if !has_any && !show_rarity && active.waystone_dangers.is_empty() {
        return None;
    }

    let bar = if is_armour_like {
        let def_row = defence_chips_row(f, p);
        let meta_row = armour_meta_row(active, has_sockets, show_rarity, p);
        col().w_full().gap(5.0).child(def_row).child(meta_row)
    } else {
        let mut left = if is_weapon {
            weapon_chips_row(item, f, p)
        } else if is_waystone {
            waystone_chips_row(item, f, p)
        } else if has_any {
            row().gap(4.0).center_y().child(
                text(clip_line(&format_item_summary(item), 52))
                    .font(p.tabular(p.description()))
                    .color(p.muted()),
            )
        } else {
            row().gap(4.0).center_y()
        };
        if has_sockets {
            left = left.child(numeric_filter_chip(
                "prop-sockets",
                "Sock",
                &f.rune_sockets,
                NumericFilterKind::RuneSockets,
                false,
                p,
            ));
        }
        let mut row_bar = row().w_full().gap(6.0).px(2.0).center_y().child(left);
        if show_rarity {
            row_bar =
                row_bar
                    .child(spacer())
                    .child(rarity_chips_row(f.rarity_filter, &active.mods, p));
        }
        row_bar
    };

    if active.waystone_dangers.is_empty() {
        return Some(bar);
    }

    let has_high = active
        .waystone_dangers
        .iter()
        .any(|w| w.severity == WaystoneDanger::High);
    let summary: String = active
        .waystone_dangers
        .iter()
        .map(|w| w.short_tag)
        .collect::<Vec<_>>()
        .join(" · ");
    let callout = if has_high {
        Callout::danger("waystone-danger", "Dangerous Waystone mods")
    } else {
        Callout::warning("waystone-danger", "Caution Waystone mods")
    }
    .description(summary)
    .build(p);
    Some(col().w_full().gap(6.0).child(bar).child(callout))
}

fn weapon_chips_row(item: &ParsedItem, f: &ItemFilterToggles, p: Paint) -> El {
    let mut chips = row().gap(4.0).center_y();
    if item.weapon.total_dps().is_some() {
        chips = chips.child(numeric_filter_chip(
            "wpn-dps",
            "DPS",
            &f.total_dps,
            NumericFilterKind::TotalDps,
            false,
            p,
        ));
    }
    if item.weapon.physical_dps().is_some() {
        chips = chips.child(numeric_filter_chip(
            "wpn-pdps",
            "pDPS",
            &f.phys_dps,
            NumericFilterKind::PhysDps,
            false,
            p,
        ));
    }
    if item.weapon.elemental_dps().is_some() {
        chips = chips.child(numeric_filter_chip(
            "wpn-edps",
            "eDPS",
            &f.ele_dps,
            NumericFilterKind::EleDps,
            false,
            p,
        ));
    }
    if item.weapon.attacks_per_second.is_some() {
        chips = chips.child(numeric_filter_chip(
            "wpn-aps",
            "APS",
            &f.aps,
            NumericFilterKind::Aps,
            false,
            p,
        ));
    }
    if item.weapon.crit_chance.is_some() {
        chips = chips.child(numeric_filter_chip(
            "wpn-crit",
            "Crit",
            &f.crit,
            NumericFilterKind::Crit,
            false,
            p,
        ));
    }
    if item.weapon.reload_time.is_some() {
        chips = chips.child(numeric_filter_chip(
            "wpn-reload",
            "Reload",
            &f.reload_time,
            NumericFilterKind::ReloadTime,
            false,
            p,
        ));
    }
    chips
}

fn waystone_chips_row(item: &ParsedItem, f: &ItemFilterToggles, p: Paint) -> El {
    let mut chips = row().gap(4.0).center_y();
    if item.waystone.tier.is_some() {
        chips = chips.child(level_range_chip(
            "map-tier",
            "T",
            &f.map_tier,
            NumericFilterKind::MapTier,
            p,
        ));
    }
    if item.waystone.pack_size.is_some() {
        chips = chips.child(numeric_filter_chip(
            "map-pack",
            "Pack%",
            &f.map_packsize,
            NumericFilterKind::MapPacksize,
            false,
            p,
        ));
    }
    if item.waystone.item_rarity.is_some() {
        chips = chips.child(numeric_filter_chip(
            "map-iir",
            "IIR%",
            &f.map_iir,
            NumericFilterKind::MapIir,
            false,
            p,
        ));
    }
    if item.waystone.revives.is_some() {
        chips = chips.child(numeric_filter_chip(
            "map-revives",
            "Rev",
            &f.map_revives,
            NumericFilterKind::MapRevives,
            false,
            p,
        ));
    }
    chips
}

fn rarity_chips_row(current: RarityFilter, mods: &[ModFilterRow], p: Paint) -> El {
    let (allow_normal, allow_magic) = allowed_non_unique_rarities(mods);
    let effective = effective_rarity_filter(current, mods);
    let mut chips = row().gap(4.0).center_y();
    for (visible, key, label, tooltip, rarity, filter) in [
        (
            allow_normal,
            "rarity-normal",
            "Normal",
            "Filter Normal (white) items; click again for Any Non-Unique",
            Rarity::Normal,
            RarityFilter::Normal,
        ),
        (
            allow_magic,
            "rarity-magic",
            "Magic",
            "Filter Magic (blue) items; click again for Any Non-Unique",
            Rarity::Magic,
            RarityFilter::Magic,
        ),
        (
            true,
            "rarity-rare",
            "Rare",
            "Filter Rare (yellow) items; click again for Any Non-Unique",
            Rarity::Rare,
            RarityFilter::Rare,
        ),
    ] {
        if !visible {
            continue;
        }
        chips = chips.child(
            rarity_filter_chip(key, label, tooltip, rarity, effective == filter, p)
                .on_press(move |s: &mut OverlayState| s.toggle_rarity_filter(filter)),
        );
    }
    chips
}

fn armour_meta_row(active: &ActiveCheck, has_sockets: bool, show_rarity: bool, p: Paint) -> El {
    let item = &active.item;
    let f = &active.item_filters;
    let mut meta_row = row().w_full().gap(6.0).px(2.0).center_y();
    if item.armour.block_chance.is_some() {
        meta_row = meta_row.child(numeric_filter_chip(
            "def-block",
            "Block%",
            &f.block,
            NumericFilterKind::Block,
            false,
            p,
        ));
    }
    if let Some(spirit) = item.armour.spirit {
        let (lbl, tone) = if f.match_spirit {
            (format!("+ Spirit {spirit}"), Tone::Accent)
        } else {
            (format!("Spirit {spirit}"), Tone::Neutral)
        };
        meta_row = meta_row.child(
            compact_filter_chip(
                "def-spirit",
                lbl,
                "Toggle minimum Spirit filter",
                tone,
                false,
                p,
            )
            .on_press(OverlayState::toggle_spirit),
        );
    }
    if has_sockets {
        meta_row = meta_row.child(numeric_filter_chip(
            "prop-sockets",
            "Sock",
            &f.rune_sockets,
            NumericFilterKind::RuneSockets,
            false,
            p,
        ));
    }
    if show_rarity {
        meta_row =
            meta_row
                .child(spacer())
                .child(rarity_chips_row(f.rarity_filter, &active.mods, p));
    }
    meta_row
}

fn defence_chips_row(f: &ItemFilterToggles, p: Paint) -> El {
    row()
        .w_full()
        .gap(5.0)
        .px(2.0)
        .center_y()
        .child(defence_range_chip(
            "def-ar",
            "AR",
            &f.armour,
            NumericFilterKind::Armour,
            p,
        ))
        .child(defence_range_chip(
            "def-ev",
            "EV",
            &f.evasion,
            NumericFilterKind::Evasion,
            p,
        ))
        .child(defence_range_chip(
            "def-es",
            "ES",
            &f.energy_shield,
            NumericFilterKind::EnergyShield,
            p,
        ))
}

fn defence_range_chip(
    key: &'static str,
    label: &'static str,
    field: &NumericFilterField,
    kind: NumericFilterKind,
    p: Paint,
) -> El {
    let full = numeric_filter_full_name(kind);
    let raw_val = field.item_value.unwrap_or(0.0);
    let val = format_amount(raw_val);
    if field.mode == ModFilterMode::Off {
        return el()
            .on_secondary_press(move |s: &mut OverlayState, _, _| s.exclude_numeric_filter(kind))
            .child(
                compact_filter_chip(
                    key,
                    format!("{label} {val}"),
                    format!("{full} — click to enable min–max range; right-click for max 0"),
                    Tone::Neutral,
                    raw_val <= 0.0,
                    p,
                )
                .on_press(move |s: &mut OverlayState| s.cycle_numeric_filter(kind)),
            );
    }

    let (btn_text, tone) = match field.mode {
        ModFilterMode::Exclude => (format!("− {label}"), Tone::Danger),
        ModFilterMode::Include => (label.to_owned(), Tone::Accent),
        ModFilterMode::Off => (label.to_owned(), Tone::Neutral),
    };
    let mode_btn = el()
        .on_secondary_press(move |s: &mut OverlayState, _, _| s.exclude_numeric_filter(kind))
        .child(
            compact_filter_chip(
                key,
                btn_text,
                format!("{full} — click to disable range; right-click for max 0"),
                tone,
                false,
                p,
            )
            .on_press(move |s: &mut OverlayState| s.cycle_numeric_filter(kind)),
        );

    let min_box = level_bound_input(key, kind, true, &field.edit, p);
    let max_box = level_bound_input(key, kind, false, &field.max_edit, p);

    row()
        .gap(3.0)
        .center_y()
        .child(mode_btn)
        .child(min_box)
        .child(text("–").font(p.meta()).color(p.faint()))
        .child(max_box)
}

fn level_range_chip(
    key: &'static str,
    label: &'static str,
    field: &NumericFilterField,
    kind: NumericFilterKind,
    p: Paint,
) -> El {
    let full = numeric_filter_full_name(kind);
    let val = format_amount(field.item_value.unwrap_or(0.0));
    if field.mode == ModFilterMode::Off {
        return compact_filter_chip(
            key,
            format!("{label} {val}"),
            format!("{full} — click to enable min–max range filter"),
            Tone::Neutral,
            false,
            p,
        )
        .on_press(move |s: &mut OverlayState| s.cycle_numeric_filter(kind));
    }

    let mode_btn = compact_filter_chip(
        key,
        label,
        format!("{full} — click to disable range filter"),
        Tone::Accent,
        false,
        p,
    )
    .on_press(move |s: &mut OverlayState| s.cycle_numeric_filter(kind));

    let min_box = level_bound_input(key, kind, true, &field.edit, p);
    let max_box = level_bound_input(key, kind, false, &field.max_edit, p);

    row()
        .gap(3.0)
        .center_y()
        .child(mode_btn)
        .child(min_box)
        .child(text("–").font(p.meta()).color(p.faint()))
        .child(max_box)
}

fn level_bound_input(
    key: &'static str,
    kind: NumericFilterKind,
    is_min: bool,
    edit: &rune::TextEdit,
    p: Paint,
) -> El {
    let full = numeric_filter_full_name(kind);
    let (suffix, placeholder, access_label) = if is_min {
        ("min", "min", format!("Minimum {full}"))
    } else {
        ("max", "max", format!("Maximum {full}"))
    };
    let tip = format!("{access_label} (scroll wheel or ↑/↓ to adjust; Shift = ±5)");
    surface::control_field(
        el().w(34.0).px(4.0).py(2.0).child(
            text_input(edit, p.tabular(p.meta()))
                .key(format!("{key}-{suffix}"))
                .label(access_label)
                .single_line()
                .placeholder(placeholder, p.faint())
                .color(p.text())
                .on_edit_opt(edit_access_opt(move |s: &mut OverlayState| {
                    if is_min {
                        s.numeric_filter_edit_mut(kind)
                    } else {
                        s.numeric_filter_max_edit_mut(kind)
                    }
                }))
                .on_step(move |s: &mut OverlayState, delta, _| {
                    s.step_numeric_filter_bound(kind, is_min, delta);
                })
                .on_submit(|s: &mut OverlayState, _| s.trigger_research()),
        ),
        p,
        p.m.radii.sm,
        false,
    )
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
        s.step_numeric_filter_bound(kind, is_min, dir * mult);
        true
    })
}

fn numeric_filter_chip(
    key: &'static str,
    label: &'static str,
    field: &NumericFilterField,
    kind: NumericFilterKind,
    zero_quiet: bool,
    p: Paint,
) -> El {
    let full = numeric_filter_full_name(kind);
    let cycle_tip = if field.invert_include_max {
        format!("{full} — cycle filter (+ max / off / − min); right-click to exclude")
    } else {
        format!("{full} — cycle filter (+ min / off / − max); right-click to exclude")
    };
    let raw_val = field.item_value.unwrap_or(0.0);
    let val = format_amount(raw_val);
    if field.mode == ModFilterMode::Off {
        return el()
            .on_secondary_press(move |s: &mut OverlayState, _, _| s.exclude_numeric_filter(kind))
            .child(
                compact_filter_chip(
                    key,
                    format!("{label} {val}"),
                    cycle_tip,
                    Tone::Neutral,
                    zero_quiet && raw_val <= 0.0,
                    p,
                )
                .on_press(move |s: &mut OverlayState| s.cycle_numeric_filter(kind)),
            );
    }

    let (btn_text, tone) = match field.mode {
        ModFilterMode::Include => (format!("+ {label}"), Tone::Accent),
        ModFilterMode::Exclude => (format!("− {label}"), Tone::Danger),
        ModFilterMode::Off => (label.to_owned(), Tone::Neutral),
    };

    let mode_btn = el()
        .on_secondary_press(move |s: &mut OverlayState, _, _| s.exclude_numeric_filter(kind))
        .child(
            compact_filter_chip(key, btn_text, cycle_tip, tone, false, p)
                .on_press(move |s: &mut OverlayState| s.cycle_numeric_filter(kind)),
        );

    let input_box = surface::control_field(
        el().w(38.0).px(4.0).py(2.0).child(
            text_input(&field.edit, p.tabular(p.meta()))
                .key(format!("{key}-input"))
                .label(format!("Value for {full} filter"))
                .single_line()
                .color(p.text())
                .on_edit_opt(edit_access_opt(move |s: &mut OverlayState| {
                    s.numeric_filter_edit_mut(kind)
                }))
                .on_step(move |s: &mut OverlayState, delta, _| {
                    s.step_numeric_filter(kind, delta);
                })
                .on_submit(|s: &mut OverlayState, _| s.trigger_research()),
        ),
        p,
        p.m.radii.sm,
        false,
    )
    .help(format!(
        "{full} filter value (scroll wheel or ↑/↓ to adjust; Shift = ±5)"
    ))
    .hit()
    .on_press(OverlayState::request_keys)
    .on_wheel(move |s: &mut OverlayState, e: rune::WheelEvent, _| {
        let raw = e.ticks.unwrap_or_else(|| e.unrouted_dy.unwrap_or(e.dy));
        if raw.abs() < 0.01 {
            return false;
        }
        let dir = if raw > 0.0 { 1 } else { -1 };
        let mult = if e.mods.shift { 5 } else { 1 };
        s.step_numeric_filter(kind, dir * mult);
        true
    });

    row().gap(3.0).center_y().child(mode_btn).child(input_box)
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
