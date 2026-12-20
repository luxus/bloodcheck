//! Wayland layer-shell price-check popup UI rendered with `anomalyco/rune`.

use bargain_parser::ParsedItem;
use bargain_trade::{PriceCheckResult, PriceDistribution, TradeListing};
use rune::{Color, Cx, El, ScrollSpec, col, edit_access_opt, el, row, spacer, text, text_input};

use crate::state::{ActiveCheck, ModFilterRow, OverlayState, PriceCheckPhase, SearchOutcome};
use crate::theme::{
    BANNER_ERR_BG, BANNER_WARN_BG, BG_CARD, BG_INPUT, BG_PANEL, BG_ROW_ALT, BORDER_GOLD,
    BORDER_SUBTLE, BTN_BG, BTN_HOVER, BTN_PRIMARY_BG, BTN_PRIMARY_HOVER, FONT_BADGE, FONT_BODY,
    FONT_BUTTON, FONT_DETAIL, FONT_MONO, FONT_SECTION, FONT_STAT_VALUE, FONT_TITLE, PILL_ACTIVE_BG,
    PILL_OFF_BG, TEXT_AMBER, TEXT_DIM, TEXT_ERROR, TEXT_MAIN, TEXT_MUTED, TEXT_OK, clip_line,
    compact_indexed, format_amount, origin_badge, rarity_color, safe_open_url, short_currency,
};

/// Top-level Rune view builder for the `bargain_poe2-overlay` layer-shell surface.
#[must_use]
pub fn overlay_view(state: &OverlayState, _: &mut Cx<OverlayState>) -> El {
    let body = match &state.phase {
        PriceCheckPhase::Hidden => el(),
        PriceCheckPhase::Copying { source } => simple_status_card(
            "bargain_poe2",
            "Copying hovered PoE 2 item…",
            &format!("Trigger: {source:?}"),
            TEXT_MUTED,
            false,
        ),
        PriceCheckPhase::GameNotFocused { active_class } => simple_status_card(
            "bargain_poe2",
            "Path of Exile 2 is not focused",
            &format!("Active window: {active_class} — Ctrl+C skipped for safety."),
            TEXT_AMBER,
            false,
        ),
        PriceCheckPhase::NoItem { detail } => simple_status_card(
            "No item copied",
            "Hover an item in PoE 2 and press the hotkey again.",
            detail,
            TEXT_MUTED,
            true,
        ),
        PriceCheckPhase::Error { message } => {
            simple_status_card("Price check error", message, "", TEXT_ERROR, true)
        }
        PriceCheckPhase::Active(active) => active_popup(state, active),
    };

    el().w_full().h_full().child(body)
}

fn simple_status_card(
    title: &str,
    headline: &str,
    detail: &str,
    headline_color: Color,
    show_settings: bool,
) -> El {
    let mut actions = row().w_full().gap(8.0).child(spacer());
    if show_settings {
        actions = actions.child(small_button("Settings", |s: &mut OverlayState| {
            s.open_settings();
        }));
    }
    actions = actions.child(small_button("Close", |s: &mut OverlayState| {
        s.dismiss();
    }));

    col()
        .w_full()
        .h_full()
        .padding(16.0)
        .gap(10.0)
        .radius(10.0)
        .fill(BG_CARD)
        .border(1.0, BORDER_GOLD)
        .hit()
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(text(title).font(FONT_TITLE).color(TEXT_MAIN))
                .child(spacer())
                .child(icon_close_button()),
        )
        .child(
            text(clip_line(headline, 72))
                .font(FONT_BODY)
                .color(headline_color),
        )
        .child(
            text(clip_line(detail, 110))
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(spacer())
        .child(actions)
}

fn active_popup(state: &OverlayState, active: &ActiveCheck) -> El {
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .radius(10.0)
        .fill(BG_CARD)
        .border(1.0, BORDER_GOLD)
        .hit()
        .child(header_bar(active))
        .child(properties_and_toggles_bar(active))
        .child(modifiers_section(active))
        .child(outcome_section(active))
        .child(footer_bar(state, active))
}

fn header_bar(active: &ActiveCheck) -> El {
    let item = &active.item;
    let title_color = rarity_color(item.rarity);
    let primary_title = item
        .name
        .as_deref()
        .or(item.base_type.as_deref())
        .unwrap_or(item.item_class.as_str());
    let subtitle = match (item.name.as_deref(), item.base_type.as_deref()) {
        (Some(_), Some(base)) => base.to_owned(),
        _ => item.item_class.clone(),
    };

    let mut meta = row().gap(6.0);
    if let Some(ilvl) = item.item_level {
        meta = meta.child(badge(&format!("ilvl {ilvl}"), TEXT_MUTED, PILL_OFF_BG));
    }
    if let Some(quality) = item.quality
        && quality > 0
    {
        meta = meta.child(badge(&format!("Q+{quality}%"), TEXT_OK, PILL_OFF_BG));
    }
    if item.flags.corrupted {
        meta = meta.child(badge("CORRUPTED", TEXT_ERROR, BANNER_ERR_BG));
    }
    meta = meta.child(badge(
        &clip_line(&active.league, 20),
        TEXT_AMBER,
        PILL_OFF_BG,
    ));

    col()
        .w_full()
        .gap(4.0)
        .padding(8.0)
        .radius(7.0)
        .fill(BG_PANEL)
        .border(1.0, BORDER_SUBTLE)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(clip_line(primary_title, 34))
                        .font(FONT_TITLE)
                        .color(title_color),
                )
                .child(spacer())
                .child(small_button("Settings", |s: &mut OverlayState| {
                    s.open_settings();
                }))
                .child(icon_close_button()),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(clip_line(&subtitle, 30))
                        .font(FONT_DETAIL)
                        .color(TEXT_MUTED),
                )
                .child(spacer())
                .child(meta),
        )
}

fn properties_and_toggles_bar(active: &ActiveCheck) -> El {
    let summary = format_item_summary(&active.item);
    let f = active.item_filters;

    let mut pills = row().gap(5.0);
    if active.item.base_type.is_some() {
        pills = pills.child(filter_pill(
            "Base",
            f.match_base_type,
            |s: &mut OverlayState| {
                s.toggle_base_type();
            },
        ));
    }
    if active.item.item_level.is_some() {
        pills = pills.child(filter_pill("ilvl", f.match_ilvl, |s: &mut OverlayState| {
            s.toggle_ilvl();
        }));
    }
    if has_defences_or_dps(&active.item) {
        pills = pills.child(filter_pill(
            "Def/DPS",
            f.match_defences_or_dps,
            |s: &mut OverlayState| s.toggle_defences(),
        ));
    }
    if active.item.flags.corrupted {
        pills = pills.child(filter_pill(
            "Corrupt",
            f.match_corrupted,
            |s: &mut OverlayState| s.toggle_corrupted(),
        ));
    }

    row()
        .w_full()
        .gap(8.0)
        .child(
            text(clip_line(&summary, 36))
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(spacer())
        .child(pills)
}

fn modifiers_section(active: &ActiveCheck) -> El {
    let enabled_count = active.mods.iter().filter(|m| m.enabled).count();
    let total_count = active.mods.len();

    let mut list = col().w_full().gap(4.0);
    if active.mods.is_empty() {
        list = list.child(
            el().padding(8.0).child(
                text("No modifier filters parsed for this item.")
                    .font(FONT_DETAIL)
                    .color(TEXT_DIM),
            ),
        );
    } else {
        for (idx, row_state) in active.mods.iter().enumerate() {
            list = list.child(mod_filter_row(idx, row_state));
        }
    }

    let scroll_list = el()
        .w_full()
        .h(176.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(list);

    col()
        .w_full()
        .gap(6.0)
        .padding(8.0)
        .radius(7.0)
        .fill(BG_PANEL)
        .border(1.0, BORDER_SUBTLE)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(format!("Modifiers ({enabled_count}/{total_count} active)"))
                        .font(FONT_SECTION)
                        .color(TEXT_MAIN),
                )
                .child(spacer())
                .child(primary_button("Search", |s: &mut OverlayState| {
                    s.trigger_research();
                })),
        )
        .child(scroll_list)
}

fn mod_filter_row(idx: usize, mod_row: &ModFilterRow) -> El {
    let (badge_label, badge_color) = origin_badge(mod_row.origin);
    let can_toggle = mod_row.stat_id.is_some();
    let check_label = if !can_toggle {
        "?"
    } else if mod_row.enabled {
        "✓"
    } else {
        " "
    };
    let check_bg = if mod_row.enabled {
        PILL_ACTIVE_BG
    } else {
        PILL_OFF_BG
    };
    let check_border = if mod_row.enabled {
        BORDER_GOLD
    } else {
        BORDER_SUBTLE
    };
    let text_color = if mod_row.enabled { TEXT_MAIN } else { TEXT_DIM };

    let min_box = el()
        .w(42.0)
        .padding(3.0)
        .radius(4.0)
        .fill(BG_INPUT)
        .border(1.0, BORDER_SUBTLE)
        .hit()
        .on_press(|s: &mut OverlayState| s.request_keys())
        .child(
            text_input(&mod_row.min_edit, FONT_DETAIL)
                .key(format!("mod-min-{idx}"))
                .label(format!("Minimum value for {}", mod_row.text))
                .single_line()
                .placeholder("min", TEXT_DIM)
                .color(TEXT_MAIN)
                .on_edit_opt(edit_access_opt(move |s: &mut OverlayState| {
                    s.mod_min_edit_mut(idx)
                }))
                .on_submit(|s: &mut OverlayState, _| s.trigger_research()),
        );

    let max_box = el()
        .w(42.0)
        .padding(3.0)
        .radius(4.0)
        .fill(BG_INPUT)
        .border(1.0, BORDER_SUBTLE)
        .hit()
        .on_press(|s: &mut OverlayState| s.request_keys())
        .child(
            text_input(&mod_row.max_edit, FONT_DETAIL)
                .key(format!("mod-max-{idx}"))
                .label(format!("Maximum value for {}", mod_row.text))
                .single_line()
                .placeholder("max", TEXT_DIM)
                .color(TEXT_MAIN)
                .on_edit_opt(edit_access_opt(move |s: &mut OverlayState| {
                    s.mod_max_edit_mut(idx)
                }))
                .on_submit(|s: &mut OverlayState, _| s.trigger_research()),
        );

    let row_bg = if idx.is_multiple_of(2) {
        BG_PANEL
    } else {
        BG_ROW_ALT
    };

    row()
        .w_full()
        .gap(5.0)
        .padding(4.0)
        .radius(4.0)
        .fill(row_bg)
        .child(
            el().w(20.0)
                .h(20.0)
                .radius(4.0)
                .fill(check_bg)
                .border(1.0, check_border)
                .hit()
                .on_press(move |s: &mut OverlayState| s.toggle_mod(idx))
                .child(text(check_label).font(FONT_DETAIL).color(TEXT_MAIN)),
        )
        .child(badge(badge_label, badge_color, PILL_OFF_BG))
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(clip_line(&mod_row.text, 44))
                    .font(FONT_DETAIL)
                    .color(text_color),
            ),
        )
        .child(min_box)
        .child(max_box)
}

fn outcome_section(active: &ActiveCheck) -> El {
    let content = match &active.outcome {
        SearchOutcome::Searching { .. } => col()
            .w_full()
            .padding(14.0)
            .gap(6.0)
            .radius(7.0)
            .fill(BG_PANEL)
            .border(1.0, BORDER_SUBTLE)
            .child(
                text("Searching GGG trade2…")
                    .font(FONT_BODY)
                    .color(TEXT_AMBER),
            )
            .child(
                text("Rate-limited queue active. Adjust filters above if needed.")
                    .font(FONT_DETAIL)
                    .color(TEXT_MUTED),
            ),
        SearchOutcome::Results(result) => results_panel(result),
        SearchOutcome::CloudflareChallenge { search_url } => {
            let url = search_url.clone();
            banner_card(
                "Cloudflare verification required (HTTP 403)",
                "Solve the challenge in your browser or update cf_clearance in Settings.",
                BANNER_WARN_BG,
                TEXT_AMBER,
                Some(("Im Browser öffnen", url)),
                true,
                false,
            )
        }
        SearchOutcome::RateLimited {
            retry_after_secs,
            browser_url,
        } => {
            let url = browser_url.clone();
            banner_card(
                &format!("Rate limited by GGG (wait {retry_after_secs}s)"),
                "Retry in a moment or open this search directly in your browser.",
                BANNER_WARN_BG,
                TEXT_AMBER,
                Some(("Open in Browser", url)),
                false,
                true,
            )
        }
        SearchOutcome::SessionExpired { browser_url } => {
            let url = browser_url.clone();
            banner_card(
                "Session expired or unauthorized (HTTP 401)",
                "Update your POESESSID cookie in Settings.",
                BANNER_ERR_BG,
                TEXT_ERROR,
                Some(("Open in Browser", url)),
                true,
                false,
            )
        }
        SearchOutcome::Failed {
            message,
            browser_url,
        } => {
            let url = browser_url.clone();
            banner_card(
                "Trade search failed",
                message,
                BANNER_ERR_BG,
                TEXT_ERROR,
                Some(("Open in Browser", url)),
                false,
                true,
            )
        }
    };

    col().w_full().grow(1.0).min_h(0.0).child(content)
}

fn results_panel(result: &PriceCheckResult) -> El {
    let mut rows = col().w_full().gap(3.0);
    if result.listings.is_empty() {
        rows = rows.child(
            el().padding(10.0).child(
                text("No matching listings found. Try disabling a modifier filter.")
                    .font(FONT_DETAIL)
                    .color(TEXT_MUTED),
            ),
        );
    } else {
        for (idx, listing) in result.listings.iter().enumerate() {
            rows = rows.child(listing_row(idx, listing));
        }
    }

    let scroll_rows = el()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(rows);

    let mut panel = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(6.0)
        .padding(8.0)
        .radius(7.0)
        .fill(BG_PANEL)
        .border(1.0, BORDER_SUBTLE);

    if let Some(dist) = &result.distribution {
        panel = panel.child(distribution_card(dist, result.total));
    } else {
        panel = panel.child(
            text(format!("{} total matches", result.total))
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        );
    }

    panel.child(scroll_rows)
}

fn distribution_card(dist: &PriceDistribution, total: usize) -> El {
    let cur = short_currency(&dist.currency);
    col()
        .w_full()
        .gap(4.0)
        .padding(7.0)
        .radius(6.0)
        .fill(BG_INPUT)
        .border(1.0, BORDER_SUBTLE)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(format!("{} {cur}", format_amount(dist.median)))
                        .font(FONT_STAT_VALUE)
                        .color(TEXT_AMBER),
                )
                .child(
                    text(format!("median  ({} sampled / {total} total)", dist.count))
                        .font(FONT_DETAIL)
                        .color(TEXT_MUTED),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(stat_chip("min", &format_amount(dist.min), cur))
                .child(stat_chip("p25", &format_amount(dist.p25), cur))
                .child(stat_chip("p75", &format_amount(dist.p75), cur))
                .child(stat_chip("max", &format_amount(dist.max), cur)),
        )
}

fn stat_chip(label: &str, value: &str, cur: &str) -> El {
    row()
        .gap(3.0)
        .child(text(label).font(FONT_BADGE).color(TEXT_DIM))
        .child(
            text(format!("{value} {cur}"))
                .font(FONT_DETAIL)
                .color(TEXT_MAIN),
        )
}

fn listing_row(idx: usize, listing: &TradeListing) -> El {
    let cur = short_currency(&listing.currency);
    let price_str = format!("{} {cur}", format_amount(listing.amount));
    let bg = if idx.is_multiple_of(2) {
        BG_PANEL
    } else {
        BG_ROW_ALT
    };

    let mut left = row().gap(6.0).child(
        el().w(74.0)
            .child(text(price_str).font(FONT_MONO).color(TEXT_AMBER)),
    );
    if listing.listed_times > 1 {
        left = left.child(badge(
            &format!("×{}", listing.listed_times),
            TEXT_OK,
            PILL_OFF_BG,
        ));
    }

    row()
        .w_full()
        .gap(8.0)
        .padding(5.0)
        .radius(4.0)
        .fill(bg)
        .child(left)
        .child(
            el().grow(1.0).min_w(0.0).child(
                text(clip_line(&listing.account_name, 22))
                    .font(FONT_DETAIL)
                    .color(TEXT_MAIN),
            ),
        )
        .child(
            text(compact_indexed(listing.indexed.as_deref()))
                .font(FONT_BADGE)
                .color(TEXT_DIM),
        )
}

fn banner_card(
    title: &str,
    detail: &str,
    bg: Color,
    accent: Color,
    browser_cta: Option<(&'static str, String)>,
    show_settings: bool,
    show_retry: bool,
) -> El {
    let mut actions = row().w_full().gap(8.0);
    if let Some((label, url)) = browser_cta {
        actions = actions.child(
            el().padding(7.0)
                .radius(6.0)
                .fill(BTN_PRIMARY_BG)
                .hover(BTN_PRIMARY_HOVER)
                .border(1.0, BORDER_GOLD)
                .hit()
                .child(text(label).font(FONT_BUTTON).color(TEXT_MAIN))
                .on_press(move |_: &mut OverlayState, tx: &mut rune::Tx| {
                    safe_open_url(tx, &url);
                }),
        );
    }
    if show_settings {
        actions = actions.child(small_button("Settings öffnen", |s: &mut OverlayState| {
            s.open_settings();
        }));
    }
    if show_retry {
        actions = actions.child(small_button("Retry", |s: &mut OverlayState| {
            s.trigger_research();
        }));
    }

    col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(7.0)
        .fill(bg)
        .border(1.0, accent)
        .child(text(clip_line(title, 56)).font(FONT_SECTION).color(accent))
        .child(
            text(clip_line(detail, 120))
                .font(FONT_DETAIL)
                .color(TEXT_MAIN),
        )
        .child(actions)
}

fn footer_bar(state: &OverlayState, active: &ActiveCheck) -> El {
    let browser_url = active.outcome.browser_url().to_owned();
    let timing = match active.search_ms {
        Some(ms) => format!("copy {}ms · search {ms}ms", active.copy_ms),
        None => format!(
            "copy {}ms · {}",
            active.copy_ms,
            clip_line(&active.target_label, 22)
        ),
    };

    let mut bar = row().w_full().gap(6.0);
    bar = bar.child(
        el().padding(6.0)
            .radius(5.0)
            .fill(BTN_BG)
            .hover(BTN_HOVER)
            .border(1.0, BORDER_SUBTLE)
            .hit()
            .child(text("Open in Browser").font(FONT_BUTTON).color(TEXT_MAIN))
            .on_press(move |_: &mut OverlayState, tx: &mut rune::Tx| {
                safe_open_url(tx, &browser_url);
            }),
    );
    bar = bar.child(small_button("Re-search", |s: &mut OverlayState| {
        s.trigger_research();
    }));
    bar = bar.child(spacer());
    if state.keys_active {
        bar = bar.child(small_button("Keys: On", |s: &mut OverlayState| {
            s.release_keys();
        }));
    }
    bar.child(text(timing).font(FONT_BADGE).color(TEXT_DIM))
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

fn has_defences_or_dps(item: &ParsedItem) -> bool {
    item.weapon.total_dps().is_some()
        || item.armour.armour.is_some()
        || item.armour.evasion.is_some()
        || item.armour.energy_shield.is_some()
        || item.armour.spirit.is_some()
}

fn badge(label: &str, fg: Color, bg: Color) -> El {
    el().padding(3.0)
        .radius(4.0)
        .fill(bg)
        .border(1.0, BORDER_SUBTLE)
        .child(text(label).font(FONT_BADGE).color(fg))
}

fn filter_pill(label: &'static str, active: bool, on_press: fn(&mut OverlayState)) -> El {
    let bg = if active { PILL_ACTIVE_BG } else { PILL_OFF_BG };
    let border = if active { BORDER_GOLD } else { BORDER_SUBTLE };
    let fg = if active { TEXT_AMBER } else { TEXT_DIM };

    el().padding(4.0)
        .radius(5.0)
        .fill(bg)
        .border(1.0, border)
        .hit()
        .child(text(label).font(FONT_BADGE).color(fg))
        .on_press(on_press)
}

fn primary_button(label: &'static str, on_press: fn(&mut OverlayState)) -> El {
    el().padding(6.0)
        .radius(5.0)
        .fill(BTN_PRIMARY_BG)
        .hover(BTN_PRIMARY_HOVER)
        .border(1.0, BORDER_GOLD)
        .hit()
        .child(text(label).font(FONT_BUTTON).color(TEXT_MAIN))
        .on_press(on_press)
}

fn small_button(label: &'static str, on_press: fn(&mut OverlayState)) -> El {
    el().padding(6.0)
        .radius(5.0)
        .fill(BTN_BG)
        .hover(BTN_HOVER)
        .border(1.0, BORDER_SUBTLE)
        .hit()
        .child(text(label).font(FONT_BUTTON).color(TEXT_MAIN))
        .on_press(on_press)
}

fn icon_close_button() -> El {
    el().w(24.0)
        .h(24.0)
        .radius(5.0)
        .fill(BTN_BG)
        .hover(BTN_HOVER)
        .border(1.0, BORDER_SUBTLE)
        .hit()
        .child(text("×").font(FONT_TITLE).color(TEXT_MAIN))
        .on_press(|s: &mut OverlayState| s.dismiss())
}
