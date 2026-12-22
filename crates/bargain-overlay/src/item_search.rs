//! Quick fuzzy Item Search overlay over the cached `poe.ninja` / `poe2scout` economy snapshot.

use std::sync::Arc;

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, Paint, SurfaceLevel, Tone, surface,
};
use bargain_platform::AppSettings;
use bargain_trade::{
    EconomyEntry, EconomySnapshot, EconomySource, TradeQuery, TradeSearchRequest,
    TradeStatusFilter, poe2db_url, poe2wiki_url, trade2_browser_url_with_query,
};
use rune::{
    El, Key, KeyEvent, OverlayHandle, OverlayPlacement, ScrollSpec, TextEdit, canvas, col, el, row,
    spacer, text,
};
use rune_kit::{ScrollBarStyle, TextInput};

use crate::economy_worker::placement_rect_with_size;
use crate::popup_header::close_button;
use crate::popup_view::{build_sparkline_shape, economy_price_parts};
use crate::state::{OverlayState, PriceCheckPhase};
use crate::theme::{clip_line, compact_filter_chip, safe_open_url};
use crate::worker::WorkerCommand;

pub const ITEM_SEARCH_WIDTH: f32 = 700.0;
pub const ITEM_SEARCH_HEIGHT: f32 = 580.0;
const MAX_RESULTS: usize = 40;

const CATEGORIES: &[(&str, Option<&str>)] = &[
    ("All", None),
    ("Currency", Some("Currency")),
    ("Uniques", Some("Uniques")),
    ("Fragments", Some("Fragments")),
    ("Runes", Some("Runes")),
    ("Essences", Some("Essences")),
    ("Delirium", Some("Delirium")),
];

/// Interactive state for the quick Item Search popup.
pub struct ItemSearchState {
    pub query: TextEdit,
    pub category_filter: Option<String>,
    pub league: String,
    pub primary_currency: String,
}

impl ItemSearchState {
    /// Creates a fresh Item Search state targeting `league`.
    #[must_use]
    pub fn new(league: String, primary_currency: String) -> Self {
        Self {
            query: TextEdit::new(""),
            category_filter: None,
            league,
            primary_currency,
        }
    }
}

/// Filters and ranks cached economy entries by query match quality and value.
#[must_use]
pub fn search_economy_entries<'a>(
    snapshot: &'a EconomySnapshot,
    query: &str,
    category_filter: Option<&str>,
    limit: usize,
) -> Vec<&'a EconomyEntry> {
    let needle = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, f64, &EconomyEntry)> = snapshot
        .entries
        .iter()
        .filter(|entry| matches_category(entry, category_filter))
        .filter_map(|entry| {
            let score = if needle.is_empty() {
                0
            } else {
                match_score(entry, &needle)?
            };
            let sort_val = if entry.divine_value > 0.0 {
                entry.divine_value
            } else {
                entry.exalted_value * 0.001
            };
            Some((score, sort_val, entry))
        })
        .collect();

    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| a.2.name.cmp(&b.2.name))
    });
    ranked.into_iter().take(limit).map(|(_, _, e)| e).collect()
}

fn is_unique_entry(entry: &EconomyEntry) -> bool {
    entry.source == EconomySource::Poe2Scout
        || entry.category.to_ascii_lowercase().starts_with("unique")
}

fn matches_category(entry: &EconomyEntry, filter: Option<&str>) -> bool {
    let Some(target) = filter else {
        return true;
    };
    if target.eq_ignore_ascii_case("Uniques") {
        return is_unique_entry(entry);
    }
    entry.category.eq_ignore_ascii_case(target)
}

fn match_score(entry: &EconomyEntry, needle: &str) -> Option<u8> {
    let name_lower = entry.name.to_ascii_lowercase();
    if name_lower == needle {
        return Some(0);
    }
    if name_lower.starts_with(needle) {
        return Some(1);
    }
    if name_lower.contains(needle) {
        return Some(2);
    }
    if let Some(base) = &entry.base_type {
        let base_lower = base.to_ascii_lowercase();
        if base_lower.starts_with(needle) {
            return Some(3);
        }
        if base_lower.contains(needle) {
            return Some(4);
        }
    }
    None
}

/// Opens the `700×580` Item Search overlay, optionally syncing the latest cached snapshot.
pub fn handle_open_item_search(
    settings: &AppSettings,
    snapshot: Option<Arc<EconomySnapshot>>,
    overlay: &OverlayHandle<OverlayState>,
    next_seq: &mut u64,
    auto_dismiss: &mut Option<(std::time::Instant, u64)>,
) {
    *auto_dismiss = None;
    *next_seq = next_seq.wrapping_add(1);
    let seq = *next_seq;
    let rect = placement_rect_with_size(ITEM_SEARCH_WIDTH, ITEM_SEARCH_HEIGHT);
    overlay.set_placement(Some(OverlayPlacement::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }));
    let league = settings.league.clone();
    let currency = settings.primary_currency.clone();
    let overlay_for_icons = overlay.clone();
    overlay.update(move |state, tx| {
        state.request_seq = seq;
        state.hold_active = false;
        state.hold_pinned = false;
        state.set_popup_rect(rect);
        if snapshot.is_some() {
            state.economy_snapshot = snapshot;
        }
        if let Some(snap) = &state.economy_snapshot {
            let initial = search_economy_entries(snap, "", None, MAX_RESULTS);
            let mut urls = crate::icon_cache::common_currency_icon_urls(snap);
            urls.extend(crate::icon_cache::entry_icon_urls(initial));
            let missing = state.icons.claim_missing(urls);
            if !missing.is_empty() {
                crate::icon_cache::spawn_icon_fetch(missing, overlay_for_icons);
            }
        }
        state.phase = PriceCheckPhase::ItemSearch(Box::new(ItemSearchState::new(league, currency)));
        state.enable_outside(ITEM_SEARCH_WIDTH, ITEM_SEARCH_HEIGHT);
        state.keys_active = true;
        tx.focus("item-search-input", true);
    });
    overlay.show();
    overlay.request_keys();
}

/// Renders the quick Item Search popup view over cached economy entries.
#[must_use]
pub fn item_search_view(state: &OverlayState, search: &ItemSearchState, p: Paint) -> El {
    let header = search_header(p);
    let search_bar = search_input_bar(search, p);
    let cat_row = category_chips_row(search.category_filter.as_deref(), p);
    let results = search_results_card(state, search, p);
    let footer = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            text(match &state.economy_snapshot {
                Some(snap) => format!("{} cached items", snap.entries.len()),
                None => "No economy cache loaded".to_owned(),
            })
            .font(p.tabular(p.meta()))
            .color(p.faint()),
        )
        .child(spacer())
        .child(
            text(clip_line(&search.league, 32))
                .font(p.tabular(p.meta()))
                .color(p.faint()),
        )
        .child(
            surface::mini_caps(p, "search-esc-hint", &["Esc"], 18.0)
                .help("Press Esc to close Item Search"),
        );

    let card = col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .preserve_focus_on_press(true)
        .hit()
        .child(header)
        .child(search_bar)
        .child(cat_row)
        .child(results)
        .child(footer);

    crate::themes::themed_surface(card, p, SurfaceLevel::Overlay, p.m.radii.xl)
}

fn search_header(p: Paint) -> El {
    let inner = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(text("Item Search").font(p.strong()).color(p.text()))
        .child(spacer())
        .child(
            Button::new("Settings")
                .key("search-settings")
                .label("Open Settings")
                .help("Open Settings")
                .tone(ButtonTone::GhostMuted)
                .size(ButtonSize::Small)
                .on_press(OverlayState::open_settings)
                .build(p),
        )
        .child(close_button(p));

    crate::themes::themed_surface(
        el().w_full().px(10.0).py(8.0).child(inner),
        p,
        SurfaceLevel::Card,
        p.m.radii.lg,
    )
}

fn search_input_bar(search: &ItemSearchState, p: Paint) -> El {
    let input = TextInput::new(&search.query)
        .plain()
        .autofocus()
        .leading_icon(p.k.glyph.search)
        .clear_button()
        .placeholder("Search currencies, uniques, fragments, runes…")
        .width(None)
        .on_edit_opt(OverlayState::item_search_query_mut)
        .on_key_preview(|s: &mut OverlayState, ev: &KeyEvent, _| {
            if matches!(ev.key, Key::Escape) {
                s.dismiss();
                return true;
            }
            false
        })
        .build(p.k)
        .key("item-search-input")
        .label("Search PoE 2 items")
        .w_full();

    surface::control_field(
        el().w_full().px(4.0).py(2.0).child(input),
        p,
        p.m.radii.md,
        false,
    )
}

fn category_chips_row(active: Option<&str>, p: Paint) -> El {
    let mut r = row().w_full().gap(4.0).center_y();
    for (label, value) in CATEGORIES {
        let is_selected = match (active, *value) {
            (None, None) => true,
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        };
        let target = value.map(str::to_owned);
        r = r.child(
            compact_filter_chip(
                format!("search-cat-{label}"),
                *label,
                format!("Filter by {label}"),
                if is_selected {
                    Tone::Accent
                } else {
                    Tone::Neutral
                },
                !is_selected,
                p,
            )
            .on_press(move |s: &mut OverlayState| s.set_item_search_category(target.clone())),
        );
    }
    r
}

fn search_results_card(state: &OverlayState, search: &ItemSearchState, p: Paint) -> El {
    let content = if let Some(snapshot) = &state.economy_snapshot {
        let matches = search_economy_entries(
            snapshot,
            &search.query.text,
            search.category_filter.as_deref(),
            MAX_RESULTS,
        );
        if matches.is_empty() {
            Callout::info("search-empty", "No matching items")
                .description("Try a shorter query or switch category to All.")
                .build(p)
        } else {
            let mut missing: Vec<String> = crate::icon_cache::common_currency_icon_urls(snapshot)
                .into_iter()
                .filter(|url| state.icons.is_unrequested(url))
                .collect();
            for url in matches
                .iter()
                .filter_map(|entry| entry.icon_url.as_deref())
                .filter(|url| state.icons.is_unrequested(url))
            {
                if missing.len() >= 24 {
                    break;
                }
                if !missing.iter().any(|existing| existing == url) {
                    missing.push(url.to_owned());
                }
            }
            if !missing.is_empty() {
                let _ = state.worker_tx.send(WorkerCommand::FetchIcons(missing));
            }
            let mut list = col().w_full().gap(3.0).pr(10.0);
            for (idx, entry) in matches.into_iter().enumerate() {
                let icon_pixels = entry
                    .icon_url
                    .as_deref()
                    .and_then(|u| state.icons.pixels(u));
                list = list.child(search_result_row(
                    state,
                    idx,
                    entry,
                    icon_pixels,
                    &search.league,
                    &search.primary_currency,
                    p,
                ));
            }
            let scroll_style = ScrollBarStyle::from_kit(p.k).always_visible();
            scroll_style.fill_viewport(
                col()
                    .key("item-search-scroll")
                    .w_full()
                    .grow(1.0)
                    .shrink()
                    .min_h(0.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(list),
            )
        }
    } else {
        col()
            .w_full()
            .gap(8.0)
            .child(
                Callout::warning("search-no-cache", "Economy cache not loaded yet")
                    .description("Sync poe.ninja & poe2scout to search live prices.")
                    .build(p),
            )
            .child(
                Button::new("Refresh economy")
                    .key("search-refresh-econ")
                    .help("Fetch latest prices from poe.ninja and poe2scout")
                    .tone(ButtonTone::Primary)
                    .size(ButtonSize::Small)
                    .on_press(|s: &mut OverlayState| {
                        let _ = s
                            .worker_tx
                            .send(WorkerCommand::RefreshEconomy { force: true });
                    })
                    .build(p),
            )
    };

    let card = col()
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .padding(8.0)
        .child(content);
    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn search_result_row(
    state: &OverlayState,
    idx: usize,
    entry: &EconomyEntry,
    icon_pixels: Option<&rune::Pixels>,
    league: &str,
    primary_currency: &str,
    p: Paint,
) -> El {
    let ((currency_id, amount_str), _) = economy_price_parts(entry, primary_currency);
    let price_el = crate::icon_cache::currency_amount_aligned_el(
        state,
        currency_id,
        &amount_str,
        52.0,
        18.0,
        p.tabular(p.strong()),
        p.text(),
    );
    let trend_positive = entry.change_pct.unwrap_or(0.0) >= 0.0;
    let trend_color = p.tone(if trend_positive {
        Tone::Success
    } else {
        Tone::Danger
    });

    let mut name_col = col().gap(1.0).child(
        text(clip_line(&entry.name, 38))
            .font(p.strong())
            .color(p.text()),
    );
    let sub = entry
        .base_type
        .as_deref()
        .unwrap_or(entry.category.as_str());
    name_col = name_col.child(text(clip_line(sub, 36)).font(p.meta()).color(p.faint()));

    let mut line = row()
        .key(format!("search-row-{idx}"))
        .w_full()
        .gap(6.0)
        .px(6.0)
        .py(4.0)
        .radius(p.m.radii.sm)
        .center_y();
    if let Some(img) = crate::icon_cache::icon_el_help(icon_pixels, 24.0, &entry.name) {
        line = line.child(img);
    }
    line = line
        .child(el().grow(1.0).min_w(0.0).child(name_col))
        .child(price_el);

    let spark_slot = if entry.sparkline.len() >= 2 {
        let shape = build_sparkline_shape(&entry.sparkline, 46.0, 18.0, trend_color);
        el().size(46.0, 18.0).min_w(46.0).child(canvas(shape))
    } else {
        el().size(46.0, 18.0).min_w(46.0)
    };
    let pct_slot = if let Some(pct) = entry.change_pct {
        let sign = if pct >= 0.0 { "+" } else { "" };
        el().w(44.0).min_w(44.0).child(
            text(format!("{sign}{pct:.0}%"))
                .font(p.tabular(p.meta()))
                .color(trend_color),
        )
    } else {
        el().w(44.0).min_w(44.0)
    };
    line = line
        .child(spark_slot)
        .child(pct_slot)
        .child(search_row_actions(idx, entry, league, p));

    if !idx.is_multiple_of(2) {
        line = line.fill(p.k.c.layer_01);
    }
    line
}

fn search_row_actions(idx: usize, entry: &EconomyEntry, league: &str, p: Paint) -> El {
    let wiki_url = poe2wiki_url(&entry.name);
    let db_url = poe2db_url(&entry.name);
    let mut actions = row()
        .w(144.0)
        .min_w(144.0)
        .gap(4.0)
        .justify_end()
        .center_y();
    if is_unique_entry(entry) {
        let trade_url = build_entry_trade_url(entry, league);
        actions = actions.child(
            Button::new("Trade")
                .key(format!("search-trade-{idx}"))
                .help("Search this unique on pathofexile.com/trade2")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &trade_url))
                .build(p),
        );
    }
    actions
        .child(
            Button::new("Wiki")
                .key(format!("search-wiki-{idx}"))
                .help("Open item on poe2wiki.net")
                .tone(ButtonTone::GhostMuted)
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &wiki_url))
                .build(p),
        )
        .child(
            Button::new("db")
                .key(format!("search-db-{idx}"))
                .help("Search item on poe2db.tw")
                .tone(ButtonTone::GhostMuted)
                .size(ButtonSize::Small)
                .on_press_tx(move |_: &mut OverlayState, tx| safe_open_url(tx, &db_url))
                .build(p),
        )
}

fn build_entry_trade_url(entry: &EconomyEntry, league: &str) -> String {
    let is_unique = is_unique_entry(entry);
    let query = TradeQuery {
        status: TradeStatusFilter {
            option: "securable".to_owned(),
        },
        name: is_unique.then(|| entry.name.clone()),
        item_type: if is_unique {
            entry.base_type.clone()
        } else {
            Some(entry.name.clone())
        },
        stats: Vec::new(),
        filters: bargain_trade::TradeFilters::default(),
    };
    let req = TradeSearchRequest::by_price_asc(query);
    trade2_browser_url_with_query(league, None, Some(&req))
}
