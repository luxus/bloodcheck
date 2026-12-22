//! Quick fuzzy Economy Search overlay over the cached `poe.ninja` / `poe2scout` economy snapshot.

use std::borrow::Cow;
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
    Anim, El, GrowthSpec, Key, KeyEvent, OverlayHandle, OverlayPlacement, ScrollSpec, TextEdit,
    canvas, col, el, icon, row, spacer, text,
};
use rune_kit::{ScrollBarStyle, TextInput};

use crate::economy_worker::placement_rect_with_size;
use crate::popup_view::{build_sparkline_shape, economy_price_parts, format_compact_count};
use crate::state::{OverlayState, PriceCheckPhase};
use crate::theme::{clip_line, compact_filter_chip, safe_open_url, short_currency};
use crate::worker::WorkerCommand;

pub const ITEM_SEARCH_WIDTH: f32 = 740.0;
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

/// Interactive state for the quick Economy Search popup.
pub struct ItemSearchState {
    pub query: TextEdit,
    pub category_filter: Option<String>,
    pub league: String,
    pub primary_currency: String,
    pub confirm_refresh_until: Option<f64>,
    pub confirm_league_until: Option<f64>,
}

impl ItemSearchState {
    /// Creates a fresh Economy Search state targeting `league`.
    #[must_use]
    pub fn new(league: String, primary_currency: String) -> Self {
        Self {
            query: TextEdit::new(""),
            category_filter: None,
            league,
            primary_currency,
            confirm_refresh_until: None,
            confirm_league_until: None,
        }
    }
}

/// Returns all matching entry indices into `snapshot.entries`, ranked by match quality and value.
#[must_use]
pub fn search_economy_entry_indices(
    snapshot: &EconomySnapshot,
    query: &str,
    category_filter: Option<&str>,
) -> Vec<usize> {
    let needle = query.trim().to_ascii_lowercase();
    let mut ranked: Vec<(u8, f64, usize, &EconomyEntry)> = snapshot
        .entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| matches_category(entry, category_filter))
        .filter_map(|(idx, entry)| {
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
            Some((score, sort_val, idx, entry))
        })
        .collect();

    ranked.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.total_cmp(&a.1))
            .then_with(|| a.3.name.cmp(&b.3.name))
    });
    ranked.into_iter().map(|(_, _, idx, _)| idx).collect()
}

/// Filters and ranks cached economy entries by query match quality and value.
#[must_use]
pub fn search_economy_entries<'a>(
    snapshot: &'a EconomySnapshot,
    query: &str,
    category_filter: Option<&str>,
    limit: usize,
) -> Vec<&'a EconomyEntry> {
    search_economy_entry_indices(snapshot, query, category_filter)
        .into_iter()
        .take(limit)
        .filter_map(|idx| snapshot.entries.get(idx))
        .collect()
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
                state.icons.enqueue_fetch(missing, overlay_for_icons);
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

/// Renders the quick Economy Search popup view over cached economy entries.
#[must_use]
pub fn item_search_view(state: &OverlayState, search: &ItemSearchState, p: Paint) -> El {
    let matches = state.economy_snapshot.as_deref().map(|snap| {
        Arc::new(search_economy_entry_indices(
            snap,
            &search.query.text,
            search.category_filter.as_deref(),
        ))
    });
    let matched_count = matches.as_ref().map(|m| m.len());
    let top_bar = search_top_bar(search, p);
    let cat_row = category_chips_row(search.category_filter.as_deref(), p);
    let results = search_results_card(state, search, matches, p);
    let footer = search_footer(state, search, matched_count, p);

    let card = col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(8.0)
        .preserve_focus_on_press(true)
        .hit()
        .child(top_bar)
        .child(cat_row)
        .child(results)
        .child(footer);

    crate::themes::themed_surface(card, p, SurfaceLevel::Overlay, p.m.radii.xl)
}

fn search_footer_update(state: &OverlayState, search: &ItemSearchState, p: Paint) -> El {
    if state.economy_loading {
        text("Updating…")
            .key("search-footer-update")
            .font(p.tabular(p.meta()))
            .color(p.muted())
    } else if search.confirm_refresh_until.is_some() {
        el().key("search-footer-update")
            .role("button")
            .label("Click again to update economy cache")
            .help("Click again to force refresh prices from poe.ninja and poe2scout")
            .px(6.0)
            .py(1.0)
            .radius(p.m.radii.sm)
            .fill(p.k.c.surface_weak)
            .hover(p.k.c.hover)
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .focusable(true)
            .on_press(|s: &mut OverlayState| {
                if let PriceCheckPhase::ItemSearch(is) = &mut s.phase {
                    is.confirm_refresh_until = None;
                }
                s.economy_loading = true;
                let _ = s
                    .worker_tx
                    .send(WorkerCommand::RefreshEconomy { force: true });
            })
            .child(
                text("Click again to update")
                    .font(p.tabular(p.meta()))
                    .color(p.tone(Tone::Warning)),
            )
    } else {
        let updated_label = match &state.economy_snapshot {
            Some(snap) => format!(
                "Updated {}",
                EconomySnapshot::format_age(snap.updated_at_unix, bargain_trade::now_unix_secs(),)
            ),
            None => "Not updated yet".to_owned(),
        };
        el().key("search-footer-update")
            .role("button")
            .label("Update economy cache")
            .help("Click to refresh economy prices")
            .px(4.0)
            .py(1.0)
            .radius(p.m.radii.sm)
            .hover(p.k.c.hover)
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .focusable(true)
            .on_press(|s: &mut OverlayState, tx: &mut rune::Tx| {
                if let PriceCheckPhase::ItemSearch(is) = &mut s.phase {
                    let until = tx.clock() + 4.0;
                    is.confirm_league_until = None;
                    is.confirm_refresh_until = Some(until);
                    tx.wake_at(until);
                }
            })
            .child(
                text(updated_label)
                    .font(p.tabular(p.meta()))
                    .color(p.faint()),
            )
    }
}

fn search_footer_league(search: &ItemSearchState, p: Paint) -> El {
    if search.confirm_league_until.is_some() {
        el().key("search-footer-league")
            .role("button")
            .label("Click again to change league")
            .help("Open Settings to change the active PoE 2 league")
            .px(6.0)
            .py(1.0)
            .radius(p.m.radii.sm)
            .fill(p.k.c.surface_weak)
            .hover(p.k.c.hover)
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .focusable(true)
            .on_press(|s: &mut OverlayState| {
                if let PriceCheckPhase::ItemSearch(is) = &mut s.phase {
                    is.confirm_league_until = None;
                }
                s.dismiss();
                let _ = s.worker_tx.send(WorkerCommand::OpenLeagueSettings);
            })
            .child(
                text("Click again to change league")
                    .font(p.tabular(p.meta()))
                    .color(p.tone(Tone::Warning)),
            )
    } else {
        el().key("search-footer-league")
            .role("button")
            .label("Change active league")
            .help("Click to change active league")
            .px(4.0)
            .py(1.0)
            .radius(p.m.radii.sm)
            .hover(p.k.c.hover)
            .hover_motion(Anim::INSTANT, Anim::INSTANT)
            .focusable(true)
            .on_press(|s: &mut OverlayState, tx: &mut rune::Tx| {
                if let PriceCheckPhase::ItemSearch(is) = &mut s.phase {
                    let until = tx.clock() + 4.0;
                    is.confirm_refresh_until = None;
                    is.confirm_league_until = Some(until);
                    tx.wake_at(until);
                }
            })
            .child(
                text(clip_line(&search.league, 32))
                    .font(p.tabular(p.meta()))
                    .color(p.faint()),
            )
    }
}

fn search_footer(
    state: &OverlayState,
    search: &ItemSearchState,
    matched_count: Option<usize>,
    p: Paint,
) -> El {
    let count_label = match (&state.economy_snapshot, matched_count) {
        (Some(snap), Some(matched)) if matched != snap.entries.len() => {
            format!("{matched} / {} items", snap.entries.len())
        }
        (Some(snap), _) => format!("{} items", snap.entries.len()),
        (None, _) => "No economy cache".to_owned(),
    };
    let close_btn = el()
        .key("search-footer-close")
        .role("button")
        .label("Close Economy Search")
        .help("Close Economy Search (Esc)")
        .px(7.0)
        .py(2.0)
        .radius(p.m.radii.sm)
        .fill(p.k.c.surface_weak)
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .focusable(true)
        .on_press(OverlayState::dismiss)
        .child(text("Close").font(p.meta()).color(p.muted()));

    row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(text(count_label).font(p.tabular(p.meta())).color(p.faint()))
        .child(text("·").font(p.meta()).color(p.faint()))
        .child(search_footer_update(state, search, p))
        .child(spacer())
        .child(search_footer_league(search, p))
        .child(close_btn)
}

fn search_top_bar(search: &ItemSearchState, p: Paint) -> El {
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

    let field = surface::control_field(
        el().w_full().px(4.0).py(2.0).child(input),
        p,
        p.m.radii.md,
        false,
    )
    .grow(1.0)
    .min_w(0.0);

    let settings_btn = el()
        .key("search-settings")
        .role("button")
        .label("Open Settings")
        .help("Open Settings")
        .size(32.0, 32.0)
        .center()
        .radius(p.m.radii.md)
        .continuous_corners()
        .fill(p.k.c.surface_weak)
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .focusable(true)
        .on_press(OverlayState::open_settings)
        .child(
            icon(&crate::icons::SETTINGS, 16.0)
                .color(p.k.c.icon_muted)
                .a11y_hidden(),
        );

    row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(field)
        .child(settings_btn)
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

fn search_col_header(p: Paint) -> El {
    row()
        .key("search-col-header")
        .w_full()
        .gap(6.0)
        .px(6.0)
        .pr(16.0)
        .pb(4.0)
        .center_y()
        .child(
            text("Item")
                .font(p.meta())
                .color(p.faint())
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            row()
                .w(75.0)
                .min_w(75.0)
                .justify_end()
                .pr(23.0)
                .child(text("Price").font(p.meta()).color(p.faint())),
        )
        .child(
            row()
                .w(74.0)
                .min_w(74.0)
                .justify_end()
                .hit()
                .help("Hourly trade volume (poe.ninja) or active listed count (poe2scout)")
                .child(text("Volume").font(p.meta()).color(p.faint())),
        )
        .child(
            el().w(96.0)
                .min_w(96.0)
                .center()
                .hit()
                .help("Price sparkline & percentage change over the last ~7 days (poe.ninja / poe2scout)")
                .child(text("7d Trend").font(p.meta()).color(p.faint())),
        )
        .child(el().w(144.0).min_w(144.0))
}

fn search_results_card(
    state: &OverlayState,
    search: &ItemSearchState,
    matches: Option<Arc<Vec<usize>>>,
    p: Paint,
) -> El {
    let content = if let (Some(snapshot), Some(match_indices)) = (&state.economy_snapshot, matches)
    {
        if match_indices.is_empty() {
            Callout::info("search-empty", "No matching items")
                .description("Try a shorter query or switch category to All.")
                .build(p)
        } else {
            let missing: Vec<String> = crate::icon_cache::common_currency_icon_urls(snapshot)
                .into_iter()
                .filter(|url| state.icons.is_unrequested(url))
                .collect();
            if !missing.is_empty() {
                let _ = state.worker_tx.send(WorkerCommand::FetchIcons(missing));
            }
            let virtual_rows = build_virtual_results_list(match_indices, search, p);
            let scroll_style = ScrollBarStyle::from_kit(p.k).always_visible();
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .min_h(0.0)
                .gap(2.0)
                .child(search_col_header(p))
                .child(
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
                            .child(virtual_rows),
                    ),
                )
        }
    } else {
        search_no_cache_view(p)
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

fn build_virtual_results_list(
    match_indices: Arc<Vec<usize>>,
    search: &ItemSearchState,
    p: Paint,
) -> El {
    let count = match_indices.len();
    let key_matches = Arc::clone(&match_indices);
    let build_matches = match_indices;
    let league = search.league.clone();
    let primary_currency = search.primary_currency.clone();

    col()
        .key("item-search-rows")
        .w_full()
        .gap(3.0)
        .pr(10.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            42.0,
            move |s: &OverlayState, idx: usize| -> Cow<'_, str> {
                if let (Some(snap), Some(&entry_idx)) =
                    (s.economy_snapshot.as_deref(), key_matches.get(idx))
                    && let Some(entry) = snap.entries.get(entry_idx)
                {
                    Cow::Owned(format!("{}|{entry_idx}", entry.name))
                } else {
                    Cow::Owned(format!("search-row-{idx}"))
                }
            },
            move |s: &OverlayState, idx: usize| -> El {
                let Some(snap) = s.economy_snapshot.as_deref() else {
                    return el().h(42.0);
                };
                let Some(&entry_idx) = build_matches.get(idx) else {
                    return el().h(42.0);
                };
                let Some(entry) = snap.entries.get(entry_idx) else {
                    return el().h(42.0);
                };
                if let Some(url) = entry.icon_url.as_deref()
                    && s.icons.is_unrequested(url)
                {
                    let _ = s
                        .worker_tx
                        .send(WorkerCommand::FetchIcons(vec![url.to_owned()]));
                }
                search_result_row(s, idx, entry, &league, &primary_currency, p)
            },
        )
}

fn search_no_cache_view(p: Paint) -> El {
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
}

fn search_result_row(
    state: &OverlayState,
    idx: usize,
    entry: &EconomyEntry,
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
        p,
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
        .center_y()
        .child(crate::icon_cache::icon_slot_or_skeleton(
            state,
            entry.icon_url.as_deref(),
            24.0,
            &entry.name,
            p,
        ))
        .child(el().grow(1.0).min_w(0.0).child(name_col))
        .child(price_el)
        .child(volume_cell(entry, p));

    let days = entry.sparkline_days.unwrap_or(7);
    let trend_tip = entry.change_pct.map(|pct| {
        let sign = if pct >= 0.0 { "+" } else { "" };
        format!(
            "{days}-day price trend ({sign}{pct:.1}% via {})",
            entry.source.label()
        )
    });
    let spark_slot = if entry.sparkline.len() >= 2 {
        let shape = build_sparkline_shape(&entry.sparkline, 46.0, 18.0, trend_color);
        let tip = trend_tip
            .clone()
            .unwrap_or_else(|| format!("{days}-day price trend ({})", entry.source.label()));
        el().size(46.0, 18.0)
            .min_w(46.0)
            .hit()
            .help(tip)
            .child(canvas(shape))
    } else {
        el().size(46.0, 18.0).min_w(46.0)
    };
    let pct_slot = if let Some(pct) = entry.change_pct {
        let sign = if pct >= 0.0 { "+" } else { "" };
        let tip = trend_tip.unwrap_or_default();
        col()
            .w(44.0)
            .min_w(44.0)
            .gap(1.0)
            .hit()
            .help(tip)
            .child(
                text(format!("{sign}{pct:.0}%"))
                    .font(p.tabular(p.meta()))
                    .color(trend_color),
            )
            .child(text(format!("{days}d")).font(p.meta()).color(p.faint()))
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

fn volume_cell(entry: &EconomyEntry, p: Paint) -> El {
    let Some(vol) = entry.volume.filter(|&v| v > 0.0) else {
        return el().w(74.0).min_w(74.0);
    };
    let count = format_compact_count(vol);
    let (top, bottom, tip) = if entry.source == EconomySource::Poe2Scout {
        let tip = format!("{count} active listings (poe2scout)");
        (count, "listed", tip)
    } else {
        let top = match entry.volume_currency.as_deref() {
            Some(cur) => format!("{count} {}", short_currency(cur)),
            None => count,
        };
        let tip = format!("{top} traded per hour (poe.ninja)");
        (top, "traded/h", tip)
    };
    col()
        .w(74.0)
        .min_w(74.0)
        .items_end()
        .gap(1.0)
        .hit()
        .help(tip)
        .child(text(top).font(p.tabular(p.meta())).color(p.muted()))
        .child(text(bottom).font(p.meta()).color(p.faint()))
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
