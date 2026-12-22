//! Filter row state, toggle presets, and preference patch helpers for the overlay.

use bargain_parser::{
    AffixSlot, ModifierOrigin, ParsedItem, ParsedModifier, PreselectPlan, PseudoModCandidate,
    WaystoneDanger, analyze_waystone_dangers, decode_anointment, is_negative_better_mod,
    suggest_min_value_bounded, suggest_unique_min_value,
};
use bargain_platform::{AppSettings, normalize_listing_status};
use bargain_trade::EconomySnapshot;
use rune::TextEdit;

pub use crate::query_builder::{
    CorruptedFilter, ItemFilterSpec, ModFilterMode, ModFilterSpec, RarityFilter,
};
use crate::theme::format_amount;

/// Interactive modifier filter row displayed inside the price-check popup.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent orthogonal modifier display and search flags"
)]
pub struct ModFilterRow {
    pub stat_id: Option<String>,
    pub alt_stat_ids: Vec<String>,
    pub origin: ModifierOrigin,
    pub affix_slot: Option<AffixSlot>,
    pub tier: Option<u32>,
    pub danger_tag: Option<(&'static str, WaystoneDanger)>,
    pub anoint_summary: Option<String>,
    pub text: String,
    pub mode: ModFilterMode,
    pub is_unique: bool,
    pub fixed_roll: bool,
    pub exact_pseudo: bool,
    pub has_value: bool,
    pub lower_is_better: bool,
    pub match_exact_origin: bool,
    pub base_value: Option<f64>,
    pub roll_min: Option<f64>,
    pub roll_max: Option<f64>,
    pub min_edit: TextEdit,
    pub max_edit: TextEdit,
}

impl ModFilterRow {
    /// Builds a filter row from a synthetic pseudo modifier candidate.
    #[must_use]
    pub fn from_pseudo(pseudo: &PseudoModCandidate, tolerance: f64) -> Self {
        let suggested = if pseudo.exact_value {
            format_amount(pseudo.value)
        } else {
            format_amount(suggest_min_value_bounded(
                pseudo.value,
                tolerance,
                None,
                None,
            ))
        };
        Self {
            stat_id: Some(pseudo.stat_id.clone()),
            alt_stat_ids: Vec::new(),
            origin: ModifierOrigin::Pseudo,
            affix_slot: pseudo.affix_slot,
            tier: None,
            danger_tag: None,
            anoint_summary: None,
            text: pseudo.text.clone(),
            mode: if pseudo.preselected {
                ModFilterMode::Include
            } else {
                ModFilterMode::Off
            },
            is_unique: false,
            fixed_roll: false,
            exact_pseudo: pseudo.exact_value,
            has_value: true,
            lower_is_better: false,
            match_exact_origin: false,
            base_value: Some(pseudo.value),
            roll_min: None,
            roll_max: None,
            min_edit: TextEdit::new(suggested),
            max_edit: TextEdit::new(""),
        }
    }

    /// Builds a filter row from a parsed modifier, keeping fixed unique rolls unchecked and exact.
    #[must_use]
    pub fn from_parsed(
        modifier: &ParsedModifier,
        is_unique: bool,
        has_advanced_mods: bool,
        tolerance: f64,
        initial_selected: bool,
        danger_tag: Option<(&'static str, WaystoneDanger)>,
        anoint_summary: Option<String>,
    ) -> Self {
        let fixed_roll = is_unique
            && ((has_advanced_mods && !modifier.has_variable_roll())
                || modifier.unscalable
                || modifier.values.is_empty());
        let first_val = modifier.values.first();
        let has_value = first_val.is_some();
        let base_value = first_val.map(|v| v.value);
        let roll_min = first_val.and_then(|v| v.min);
        let roll_max = first_val.and_then(|v| v.max);
        let lower_is_better =
            first_val.is_some_and(|v| is_negative_better_mod(&modifier.text, v.value));

        let (mode, min_text, max_text) = if fixed_roll {
            let exact = first_val.map_or_default(|v| format_amount(v.value));
            (ModFilterMode::Off, exact, String::new())
        } else {
            let initial = if initial_selected && modifier.stat_id.is_some() {
                ModFilterMode::Include
            } else {
                ModFilterMode::Off
            };
            if lower_is_better {
                let suggested_max = first_val.map_or_default(|v| {
                    format_amount(suggest_max_bound(v.value, tolerance, v.min, v.max))
                });
                (initial, String::new(), suggested_max)
            } else {
                let suggested = first_val.map_or_default(|v| {
                    let min_val = if is_unique {
                        suggest_unique_min_value(v.value, tolerance, v.min, v.max)
                    } else {
                        suggest_min_value_bounded(v.value, tolerance, v.min, v.max)
                    };
                    format_amount(min_val)
                });
                (initial, suggested, String::new())
            }
        };
        Self {
            stat_id: modifier.stat_id.clone(),
            alt_stat_ids: modifier.alt_stat_ids.clone(),
            origin: modifier.origin,
            affix_slot: modifier.affix_slot,
            tier: modifier.tier,
            danger_tag,
            anoint_summary,
            text: modifier.text.clone(),
            mode,
            is_unique,
            fixed_roll,
            exact_pseudo: false,
            has_value,
            lower_is_better,
            match_exact_origin: false,
            base_value,
            roll_min,
            roll_max,
            min_edit: TextEdit::new(min_text),
            max_edit: TextEdit::new(max_text),
        }
    }

    /// Cycles this modifier filter through `Off -> Include (+) -> Exclude (−) -> Off`.
    pub fn cycle_mode(&mut self) {
        if self.stat_id.is_none() {
            return;
        }
        self.mode = match self.mode {
            ModFilterMode::Off => ModFilterMode::Include,
            ModFilterMode::Include => ModFilterMode::Exclude,
            ModFilterMode::Exclude => ModFilterMode::Off,
        };
    }

    /// Toggles directly between `Exclude (−)` and `Off` (right-click shortcut).
    pub fn toggle_exclude(&mut self) {
        if self.stat_id.is_none() {
            return;
        }
        self.mode = if self.mode == ModFilterMode::Exclude {
            ModFilterMode::Off
        } else {
            ModFilterMode::Exclude
        };
    }

    /// Steps the `min` or `max` bound by `steps` increments (wheel or arrow keys).
    ///
    /// Returns `true` when the row value changed.
    pub fn step_bound(&mut self, is_min: bool, steps: i32) -> bool {
        if steps == 0 || self.stat_id.is_none() || !self.has_value {
            return false;
        }
        let current = if is_min {
            parse_optional_f64(&self.min_edit.text)
        } else {
            parse_optional_f64(&self.max_edit.text)
        };
        let seed = current
            .or_else(|| {
                if is_min {
                    None
                } else {
                    parse_optional_f64(&self.min_edit.text)
                }
            })
            .or(self.base_value)
            .unwrap_or(0.0);

        let is_decimal = self
            .base_value
            .is_some_and(|v| (v - v.round()).abs() > 1e-6)
            || current.is_some_and(|v| (v - v.round()).abs() > 1e-6);
        let step_size = if is_decimal { 0.1 } else { 1.0 };

        let mut next = seed + f64::from(steps) * step_size;
        if is_decimal {
            next = (next * 10.0).round() / 10.0;
        } else {
            next = next.round();
        }
        if let (Some(lo), Some(hi)) = (self.roll_min, self.roll_max) {
            next = next.clamp(lo, hi);
        } else if self.base_value.is_some_and(|v| v >= 0.0) && next < 0.0 {
            next = 0.0;
        }

        let formatted = format_amount(next);
        if is_min {
            self.min_edit = TextEdit::new(formatted);
        } else {
            self.max_edit = TextEdit::new(formatted);
        }
        if self.mode == ModFilterMode::Off {
            self.mode = ModFilterMode::Include;
        }
        true
    }

    /// Returns `true` when this row came from a fractured mod with a `fractured.*` stat ID.
    #[must_use]
    pub fn is_fractured_toggleable(&self) -> bool {
        self.origin == ModifierOrigin::Fractured
            && self
                .stat_id
                .as_deref()
                .is_some_and(|id| id.starts_with("fractured."))
    }

    /// Returns `true` when this row can switch between its special tag (`fractured.*`,
    /// `desecrated.*`, `crafted.*`) and normalized `explicit.*`.
    #[must_use]
    pub fn is_origin_toggleable(&self) -> bool {
        self.stat_id.as_deref().is_some_and(|id| match self.origin {
            ModifierOrigin::Fractured => id.starts_with("fractured."),
            ModifierOrigin::Desecrated => id.starts_with("desecrated."),
            ModifierOrigin::Crafted => id.starts_with("crafted."),
            _ => false,
        })
    }

    fn normalize_stat_id_for_origin(&self, id: &str) -> String {
        if self.is_origin_toggleable() && !self.match_exact_origin {
            for prefix in ["fractured.", "desecrated.", "crafted."] {
                if let Some(rest) = id.strip_prefix(prefix) {
                    return format!("explicit.{rest}");
                }
            }
        }
        id.to_owned()
    }

    /// Returns the stat ID sent to `trade2`: `explicit.*` by default for fractured, desecrated,
    /// and crafted mods, or the exact tagged ID when opted in.
    #[must_use]
    pub fn effective_stat_id(&self) -> Option<String> {
        let id = self.stat_id.as_ref()?;
        Some(self.normalize_stat_id_for_origin(id))
    }

    /// Toggles exact-origin filtering (`fractured.*`, `desecrated.*`, `crafted.*`) on this row.
    pub fn toggle_origin_only(&mut self) -> bool {
        if !self.is_origin_toggleable() {
            return false;
        }
        self.match_exact_origin = !self.match_exact_origin;
        if self.match_exact_origin && self.mode == ModFilterMode::Off {
            self.mode = ModFilterMode::Include;
        }
        true
    }

    /// Recomputes `min_edit` (or `max_edit` for lower-is-better stats) for a new tolerance multiplier (`1.0` for exact values).
    pub fn apply_tolerance(&mut self, tolerance: f64) {
        if !self.has_value || self.fixed_roll || self.exact_pseudo {
            return;
        }
        let Some(val) = self.base_value else {
            return;
        };
        if self.lower_is_better {
            let suggested = suggest_max_bound(val, tolerance, self.roll_min, self.roll_max);
            self.min_edit = TextEdit::new("");
            self.max_edit = TextEdit::new(format_amount(suggested));
            return;
        }
        let suggested = if self.is_unique {
            suggest_unique_min_value(val, tolerance, self.roll_min, self.roll_max)
        } else {
            suggest_min_value_bounded(val, tolerance, self.roll_min, self.roll_max)
        };
        self.min_edit = TextEdit::new(format_amount(suggested));
    }

    pub(crate) fn to_spec(&self) -> Option<ModFilterSpec> {
        let id = self.effective_stat_id()?;
        let mut alt_stat_ids = Vec::new();
        for raw_alt in &self.alt_stat_ids {
            let norm = self.normalize_stat_id_for_origin(raw_alt);
            if !norm.is_empty() && norm != id && !alt_stat_ids.contains(&norm) {
                alt_stat_ids.push(norm);
            }
        }
        let (min, max) = if self.has_value {
            (
                parse_optional_f64(&self.min_edit.text),
                parse_optional_f64(&self.max_edit.text),
            )
        } else {
            (None, None)
        };
        Some(ModFilterSpec {
            stat_id: id,
            alt_stat_ids,
            mode: self.mode,
            min,
            max,
        })
    }
}

impl crate::state::OverlayState {
    /// Toggles a specific non-unique rarity filter (`Normal` / `Magic` / `Rare`), falling back to `NonUnique`.
    pub fn toggle_rarity_filter(&mut self, target: RarityFilter) {
        self.pin_overlay();
        if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.rarity_filter = if active.item_filters.rarity_filter == target {
                RarityFilter::NonUnique
            } else {
                target
            };
        }
        self.reschedule_if_waiting();
    }

    /// Toggles exact-origin search (`fractured.*`/`desecrated.*`/`crafted.*` vs `explicit.*`).
    pub fn toggle_mod_origin(&mut self, index: usize) {
        self.pin_overlay();
        let changed = if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase
            && let Some(row) = active.mods.get_mut(index)
        {
            row.toggle_origin_only()
        } else {
            false
        };
        if changed {
            self.reschedule_if_waiting();
        }
    }

    /// Toggles fractured-only search on all fractured modifier rows at once.
    pub fn toggle_all_fractured(&mut self) {
        self.pin_overlay();
        let changed = if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase {
            let any_on = active
                .mods
                .iter()
                .any(|m| m.is_fractured_toggleable() && m.match_exact_origin);
            let next = !any_on;
            let mut updated = false;
            for row in &mut active.mods {
                if row.is_fractured_toggleable() {
                    row.match_exact_origin = next;
                    if next && row.mode == ModFilterMode::Off {
                        row.mode = ModFilterMode::Include;
                    }
                    updated = true;
                }
            }
            updated
        } else {
            false
        };
        if changed {
            self.reschedule_if_waiting();
        }
    }

    /// Toggles popup modifier and defence bounds between exact values and the configured `±%` range.
    pub fn toggle_exact_values(&mut self) {
        self.pin_overlay();
        let changed = if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase {
            let next_exact = !active.item_filters.exact_values;
            active.item_filters.exact_values = next_exact;
            let tol = if next_exact {
                1.0
            } else {
                active.item_filters.range_tolerance
            };
            active.item_filters.min_roll_tolerance = tol;
            for row in &mut active.mods {
                row.apply_tolerance(tol);
            }
            for field in [
                &mut active.item_filters.armour,
                &mut active.item_filters.evasion,
                &mut active.item_filters.energy_shield,
                &mut active.item_filters.total_dps,
                &mut active.item_filters.phys_dps,
                &mut active.item_filters.ele_dps,
                &mut active.item_filters.aps,
                &mut active.item_filters.crit,
                &mut active.item_filters.reload_time,
                &mut active.item_filters.block,
            ] {
                field.apply_defence_tolerance(tol);
            }
            true
        } else {
            false
        };
        if changed {
            self.reschedule_if_waiting();
        }
    }

    /// Cycles the tri-state `Corrupted` filter (`Any -> Yes -> No -> Any`).
    pub fn cycle_corrupted_filter(&mut self) {
        self.pin_overlay();
        if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.corrupted_filter = match active.item_filters.corrupted_filter {
                CorruptedFilter::Any => CorruptedFilter::Yes,
                CorruptedFilter::Yes => CorruptedFilter::No,
                CorruptedFilter::No => CorruptedFilter::Any,
            };
        }
        self.reschedule_if_waiting();
    }

    /// Toggles collapsing multiple listings from the same seller and re-searches if results are shown.
    pub fn toggle_collapse_sellers(&mut self) {
        self.pin_overlay();
        let should_research = if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase
        {
            active.item_filters.collapse_sellers = !active.item_filters.collapse_sellers;
            matches!(active.outcome, crate::state::SearchOutcome::Results(_))
        } else {
            false
        };
        if should_research {
            self.trigger_research();
        } else {
            self.reschedule_if_waiting();
        }
    }

    /// Cycles listing age filter (`Any -> 1day -> 3days -> 1week -> Any`) and re-searches if results are shown.
    pub fn cycle_indexed_age(&mut self) {
        self.pin_overlay();
        let should_research = if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase
        {
            active.item_filters.indexed_age = match active.item_filters.indexed_age.as_deref() {
                None => Some("1day".to_owned()),
                Some("1day") => Some("3days".to_owned()),
                Some("3days") => Some("1week".to_owned()),
                Some(_) => None,
            };
            matches!(active.outcome, crate::state::SearchOutcome::Results(_))
        } else {
            false
        };
        if should_research {
            self.trigger_research();
        } else {
            self.reschedule_if_waiting();
        }
    }

    /// Returns a mutable reference to a numeric chip's maximum bound editor (used by `ilvl`/`Req`).
    pub fn numeric_filter_max_edit_mut(
        &mut self,
        kind: NumericFilterKind,
    ) -> Option<&mut TextEdit> {
        if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase {
            return Some(&mut active.item_filters.field_mut(kind).max_edit);
        }
        None
    }

    /// Steps either the `min` or `max` bound of a numeric chip via scroll wheel or arrow keys.
    pub fn step_numeric_filter_bound(&mut self, kind: NumericFilterKind, is_min: bool, steps: i32) {
        self.pin_overlay();
        let changed = if let crate::state::PriceCheckPhase::Active(active) = &mut self.phase {
            active
                .item_filters
                .field_mut(kind)
                .step_bound(is_min, steps)
        } else {
            false
        };
        if changed {
            self.reschedule_if_waiting();
        }
    }
}

/// Formats an anointment modifier's distilled emotions and optional estimated cost from economy data.
fn format_anoint_summary(mod_text: &str, snapshot: Option<&EconomySnapshot>) -> Option<String> {
    let emotions = decode_anointment(mod_text)?;
    let short_names: Vec<&str> = emotions
        .iter()
        .map(|name| name.strip_prefix("Distilled ").unwrap_or(name))
        .collect();
    let label = short_names.join(" + ");
    if let Some(snap) = snapshot {
        let mut total_ex = 0.0;
        let mut all_found = true;
        for full_name in emotions {
            if let Some(entry) = snap.lookup(full_name, None) {
                total_ex += entry.exalted_value;
            } else {
                all_found = false;
                break;
            }
        }
        if all_found && total_ex > 0.0 {
            return Some(format!("{label} (~{} ex)", format_amount(total_ex)));
        }
    }
    Some(label)
}

/// Builds and stably sorts modifier filter rows grouped by Pseudo, Enchant, Implicit, Rune,
/// Prefixes (+ Empty Prefix), Suffixes (+ Empty Suffix), and remaining Explicit mods.
#[must_use]
pub fn build_sorted_mod_rows(
    item: &ParsedItem,
    plan: &PreselectPlan,
    tolerance: f64,
    economy_snapshot: Option<&EconomySnapshot>,
) -> Vec<ModFilterRow> {
    let is_unique = item.rarity == Some(bargain_parser::Rarity::Unique);
    let has_advanced_mods = item.has_advanced_mods;
    let dangers = analyze_waystone_dangers(item);
    let mut rows: Vec<ModFilterRow> = plan
        .pseudo_mods
        .iter()
        .map(|p| ModFilterRow::from_pseudo(p, tolerance))
        .collect();
    rows.extend(item.modifiers.iter().enumerate().map(|(idx, m)| {
        let selected = plan.selected_indices.get(idx).copied().unwrap_or(false);
        let danger_tag = dangers
            .iter()
            .find(|w| w.mod_index == idx)
            .map(|w| (w.short_tag, w.severity));
        let anoint_summary = format_anoint_summary(&m.text, economy_snapshot);
        ModFilterRow::from_parsed(
            m,
            is_unique,
            has_advanced_mods,
            tolerance,
            selected,
            danger_tag,
            anoint_summary,
        )
    }));
    rows.sort_by_key(mod_sort_rank);
    rows
}

const fn mod_sort_rank(row: &ModFilterRow) -> u8 {
    match (row.origin, row.affix_slot) {
        (ModifierOrigin::Pseudo, None) => 0,
        (ModifierOrigin::Corrupted | ModifierOrigin::Enchant, _) => 1,
        (ModifierOrigin::Implicit, _) => 2,
        (ModifierOrigin::Rune, _) => 3,
        (ModifierOrigin::Pseudo, Some(AffixSlot::Prefix)) => 5,
        (ModifierOrigin::Pseudo, Some(AffixSlot::Suffix)) => 7,
        (_, Some(AffixSlot::Prefix)) | (ModifierOrigin::Prefix, _) => 4,
        (_, Some(AffixSlot::Suffix)) | (ModifierOrigin::Suffix, _) => 6,
        _ => 8,
    }
}

/// Ordered `trade2` status modes cycled by the overlay pill and Settings segmented control.
pub const LISTING_STATUSES: &[(&str, &str)] = &[
    ("securable", "Instant"),
    ("available", "All Online"),
    ("online", "Online"),
    ("any", "Any"),
];

/// Returns the short UI label for a `trade2` listing status code.
#[must_use]
pub fn listing_status_label(status: &str) -> &'static str {
    match status {
        "available" => "All Online",
        "online" => "Online",
        "any" => "Any",
        _ => "Instant",
    }
}

/// Returns the segmented control index for a `trade2` listing status code.
#[must_use]
pub fn listing_status_index(status: &str) -> usize {
    match status {
        "available" => 1,
        "online" => 2,
        "any" => 3,
        _ => 0,
    }
}

/// Returns the `trade2` status code for a segmented control index.
#[must_use]
pub fn listing_status_from_index(index: usize) -> &'static str {
    match index {
        1 => "available",
        2 => "online",
        3 => "any",
        _ => "securable",
    }
}

/// Returns the segmented control index for a global shortcut backend mode.
#[must_use]
pub fn hotkey_backend_index(raw: &str) -> usize {
    match raw {
        "portal" => 1,
        "manual" => 2,
        _ => 0,
    }
}

/// Returns the global shortcut backend mode string for a segmented control index.
#[must_use]
pub fn hotkey_backend_from_index(index: usize) -> &'static str {
    match index {
        1 => "portal",
        2 => "manual",
        _ => "auto",
    }
}

/// Maps `auto_search_mode` + `auto_search_delay_ms` to segmented preset index (`Instant`, `0.5s`, `1.0s`, `Manual`).
#[must_use]
pub fn auto_search_preset_index(mode: &str, delay_ms: u64) -> usize {
    match mode {
        "instant" => 0,
        "manual" => 3,
        _ if delay_ms >= 800 => 2,
        _ => 1,
    }
}

/// Maps a segmented preset index to `(auto_search_mode, auto_search_delay_ms)`.
#[must_use]
pub fn auto_search_from_preset(index: usize) -> (&'static str, u64) {
    match index {
        0 => ("instant", 500),
        2 => ("delay", 1000),
        3 => ("manual", 500),
        _ => ("delay", 500),
    }
}

/// Returns segmented control index for `stat_fill_mode` (`± %`, `Exact`).
#[must_use]
pub fn stat_fill_mode_index(mode: &str) -> usize {
    usize::from(mode == "exact")
}

/// Returns `stat_fill_mode` string for a segmented control index.
#[must_use]
pub fn stat_fill_mode_from_index(index: usize) -> &'static str {
    if index == 1 { "exact" } else { "percent" }
}

/// Returns segmented control index for `primary_currency` (`Exalted Orb`, `Chaos Orb`).
#[must_use]
pub fn primary_currency_index(currency: &str) -> usize {
    usize::from(currency == "chaos")
}

/// Returns `primary_currency` string for a segmented control index.
#[must_use]
pub fn primary_currency_from_index(index: usize) -> &'static str {
    if index == 1 { "chaos" } else { "exalted" }
}

/// Returns segmented control index for `preselect_mode` (`Smart`, `All`, `None`).
#[must_use]
pub fn preselect_mode_index(mode: &str) -> usize {
    match mode {
        "all" => 1,
        "none" => 2,
        _ => 0,
    }
}

/// Returns `preselect_mode` string for a segmented control index.
#[must_use]
pub fn preselect_mode_from_index(index: usize) -> &'static str {
    match index {
        1 => "all",
        2 => "none",
        _ => "smart",
    }
}

/// Partial immediate preference update sent from Settings controls to the worker thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreferencePatch {
    pub league: Option<String>,
    pub client_txt_path: Option<String>,
    pub listing_status: Option<String>,
    pub restore_clipboard: Option<bool>,
    pub auto_search_mode: Option<String>,
    pub auto_search_delay_ms: Option<u64>,
    pub stat_fill_mode: Option<String>,
    pub stat_fill_percent: Option<u32>,
    pub primary_currency: Option<String>,
    pub preselect_mode: Option<String>,
    pub always_select_mods: Option<String>,
    pub always_ignore_mods: Option<String>,
    pub show_wiki_link: Option<bool>,
    pub show_poe2db_link: Option<bool>,
    pub show_coe_link: Option<bool>,
    pub auto_check_updates: Option<bool>,
    pub theme: Option<String>,
    pub dark_mode: Option<bool>,
    pub setup_dismissed: Option<bool>,
}

/// Applies a [`PreferencePatch`] to `settings`, returning `(sanitized_settings, league_changed)`.
#[must_use]
pub fn apply_preference_patch(
    patch: PreferencePatch,
    settings: &AppSettings,
) -> (AppSettings, bool) {
    let mut updated = settings.clone();
    let league_changed = patch.league.is_some();
    if let Some(next_league) = patch.league {
        updated.league = next_league;
    }
    if let Some(next_path) = patch.client_txt_path {
        updated.client_txt_path = Some(next_path);
    }
    if let Some(next_status) = patch.listing_status {
        updated.listing_status = next_status;
    }
    if let Some(next_restore) = patch.restore_clipboard {
        updated.restore_clipboard = next_restore;
    }
    if let Some(next_mode) = patch.auto_search_mode {
        updated.auto_search_mode = next_mode;
    }
    if let Some(next_delay) = patch.auto_search_delay_ms {
        updated.auto_search_delay_ms = next_delay;
    }
    if let Some(next_fill_mode) = patch.stat_fill_mode {
        updated.stat_fill_mode = next_fill_mode;
    }
    if let Some(next_fill_pct) = patch.stat_fill_percent {
        updated.stat_fill_percent = next_fill_pct;
    }
    if let Some(next_currency) = patch.primary_currency {
        updated.primary_currency = next_currency;
    }
    if let Some(next_preselect) = patch.preselect_mode {
        updated.preselect_mode = next_preselect;
    }
    if let Some(v) = patch.always_select_mods {
        updated.always_select_mods = v;
    }
    if let Some(v) = patch.always_ignore_mods {
        updated.always_ignore_mods = v;
    }
    if let Some(v) = patch.show_wiki_link {
        updated.show_wiki_link = v;
    }
    if let Some(v) = patch.show_poe2db_link {
        updated.show_poe2db_link = v;
    }
    if let Some(v) = patch.show_coe_link {
        updated.show_coe_link = v;
    }
    if let Some(v) = patch.auto_check_updates {
        updated.auto_check_updates = v;
    }
    if let Some(next_theme) = patch.theme {
        updated.theme = next_theme;
    }
    if let Some(next_dark) = patch.dark_mode {
        updated.dark_mode = next_dark;
    }
    if let Some(dismissed) = patch.setup_dismissed {
        updated.setup_dismissed = dismissed;
    }
    (updated.sanitized(), league_changed)
}

/// Numeric item-level / defence / weapon / waystone filter fields supporting editable `+`/`−`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumericFilterKind {
    Ilvl,
    ReqLevel,
    Armour,
    Evasion,
    EnergyShield,
    TotalDps,
    PhysDps,
    EleDps,
    Aps,
    Crit,
    ReloadTime,
    Block,
    RuneSockets,
    MapTier,
    MapPacksize,
    MapIir,
    MapRevives,
}

/// Interactive numeric chip (`Off`, `Include (+ min)`, `Exclude (− max)`) with inline editor.
/// Range fields (`is_range == true`) toggle cleanly between `Off` and `min–max` range inputs.
/// Inverted fields (`invert_include_max == true`, e.g. Reload Time) emit `max` on `Include`.
#[allow(
    clippy::struct_excessive_bools,
    reason = "orthogonal numeric chip behavior flags: range mode, tolerance sync, decimal step, inverted bound"
)]
pub struct NumericFilterField {
    pub is_range: bool,
    pub respects_tolerance: bool,
    pub is_decimal: bool,
    pub invert_include_max: bool,
    pub mode: ModFilterMode,
    pub item_value: Option<f64>,
    pub include_default: f64,
    pub exclude_default: f64,
    pub edit: TextEdit,
    pub max_edit: TextEdit,
}

impl NumericFilterField {
    /// Creates an `AR`/`EV`/`ES` min–max range chip starting `Include` (`min = q20*tol`) when
    /// non-zero, or `Off` with `max = 0` ready for one-click exclusion when zero.
    #[must_use]
    pub fn new_defence(item_value: Option<u32>, tolerance: f64) -> Self {
        let nonzero = item_value.filter(|&v| v > 0).map(f64::from);
        let include_default = numeric_include_default(nonzero, tolerance, false);
        let (mode, min_text, max_text) = if nonzero.is_some() {
            (
                ModFilterMode::Include,
                format_amount(include_default),
                String::new(),
            )
        } else {
            (ModFilterMode::Off, String::new(), "0".to_owned())
        };
        Self {
            is_range: true,
            respects_tolerance: true,
            is_decimal: false,
            invert_include_max: false,
            mode,
            item_value: item_value.map(f64::from),
            include_default,
            exclude_default: 0.0,
            edit: TextEdit::new(min_text),
            max_edit: TextEdit::new(max_text),
        }
    }

    /// Creates a generic numeric filter chip with optional auto-enable, decimal formatting, or inverted bound.
    #[must_use]
    pub fn new_numeric(
        item_value: Option<f64>,
        tolerance: f64,
        start_enabled: bool,
        is_decimal: bool,
        invert_include_max: bool,
    ) -> Self {
        let nonzero = item_value.filter(|&v| v > 0.0 && v.is_finite());
        let include_default = if invert_include_max {
            nonzero.map_or(1.0, |v| {
                let tol = if tolerance.is_finite() {
                    tolerance.clamp(0.5, 1.0)
                } else {
                    0.9
                };
                let scaled = v * (2.0 - tol);
                if is_decimal {
                    (scaled * 100.0).round() / 100.0
                } else {
                    scaled.round()
                }
            })
        } else {
            numeric_include_default(nonzero, tolerance, is_decimal)
        };
        let exclude_default = nonzero.unwrap_or(0.0);
        let (mode, initial_text) = if start_enabled && nonzero.is_some() {
            (ModFilterMode::Include, format_amount(include_default))
        } else if let Some(val) = nonzero {
            (ModFilterMode::Off, format_amount(val))
        } else {
            (ModFilterMode::Off, "0".to_owned())
        };
        Self {
            is_range: false,
            respects_tolerance: true,
            is_decimal,
            invert_include_max,
            mode,
            item_value,
            include_default,
            exclude_default,
            edit: TextEdit::new(initial_text),
            max_edit: TextEdit::new(""),
        }
    }

    /// Creates an `ilvl` / `Req Lvl` chip starting with `min = item_value` and empty `max`.
    #[must_use]
    pub fn new_level(item_value: Option<u32>, start_enabled: bool) -> Self {
        let val = f64::from(item_value.unwrap_or(0));
        let mode = if start_enabled && item_value.is_some() {
            ModFilterMode::Include
        } else {
            ModFilterMode::Off
        };
        Self {
            is_range: true,
            respects_tolerance: false,
            is_decimal: false,
            invert_include_max: false,
            mode,
            item_value: item_value.map(f64::from),
            include_default: val,
            exclude_default: val,
            edit: TextEdit::new(format_amount(val)),
            max_edit: TextEdit::new(""),
        }
    }

    /// Updates a numeric field's default bound for a new tolerance multiplier.
    pub fn apply_defence_tolerance(&mut self, tolerance: f64) {
        if !self.respects_tolerance {
            return;
        }
        let nonzero = self.item_value.filter(|&v| v > 0.0 && v.is_finite());
        if nonzero.is_none() {
            return;
        }
        if self.invert_include_max {
            let tol = if tolerance.is_finite() {
                tolerance.clamp(0.5, 1.0)
            } else {
                0.9
            };
            self.include_default = nonzero.map_or(1.0, |v| {
                let scaled = v * (2.0 - tol);
                if self.is_decimal {
                    (scaled * 100.0).round() / 100.0
                } else {
                    scaled.round()
                }
            });
        } else {
            self.include_default = numeric_include_default(nonzero, tolerance, self.is_decimal);
        }
        if self.mode == ModFilterMode::Include {
            self.edit = TextEdit::new(format_amount(self.include_default));
        }
    }

    /// Cycles mode on left-click (`Off ↔ active` for range chips, 3-state for single-bound chips).
    pub fn cycle(&mut self, zero_prefers_exclude: bool) {
        if self.is_range {
            self.mode = if self.mode == ModFilterMode::Off {
                if zero_prefers_exclude && self.item_value.unwrap_or(0.0) <= 0.0 {
                    self.edit = TextEdit::new("");
                    self.max_edit = TextEdit::new(format_amount(self.exclude_default));
                    ModFilterMode::Exclude
                } else {
                    if self.edit.text.trim().is_empty() && self.max_edit.text.trim().is_empty() {
                        self.edit = TextEdit::new(format_amount(self.include_default));
                    }
                    ModFilterMode::Include
                }
            } else {
                ModFilterMode::Off
            };
            return;
        }
        let has_nonzero = !zero_prefers_exclude || self.item_value.is_some_and(|v| v > 0.0);
        self.mode = cycle_defence_mode(self.mode, has_nonzero);
        match self.mode {
            ModFilterMode::Include => {
                self.edit = TextEdit::new(format_amount(self.include_default));
            }
            ModFilterMode::Exclude => {
                self.edit = TextEdit::new(format_amount(self.exclude_default));
            }
            ModFilterMode::Off => {}
        }
    }

    /// Directly toggles `Exclude (max = 0)` / `Off` on right-click (`AR`/`EV`/`ES` and single chips).
    pub fn toggle_exclude(&mut self) {
        if self.is_range && !self.respects_tolerance {
            self.mode = ModFilterMode::Off;
            return;
        }
        self.mode = toggle_defence_exclude(self.mode);
        if self.mode == ModFilterMode::Exclude {
            if self.is_range {
                self.edit = TextEdit::new("");
                self.max_edit = TextEdit::new(format_amount(self.exclude_default));
            } else {
                self.edit = TextEdit::new(format_amount(self.exclude_default));
            }
        }
    }

    /// Adjusts the primary numeric bound by `steps` increments (wheel or arrow keys).
    pub fn step(&mut self, steps: i32) -> bool {
        self.step_bound(true, steps)
    }

    /// Adjusts either the `min` (`is_min == true`) or `max` bound by `steps` increments.
    pub fn step_bound(&mut self, is_min: bool, steps: i32) -> bool {
        if steps == 0 {
            return false;
        }
        let fallback = if self.mode == ModFilterMode::Exclude {
            self.exclude_default
        } else {
            self.include_default
        };
        let seed = if is_min {
            parse_optional_f64(&self.edit.text).unwrap_or(fallback)
        } else {
            parse_optional_f64(&self.max_edit.text)
                .or_else(|| parse_optional_f64(&self.edit.text))
                .unwrap_or(fallback)
        };
        let step_size = if self.is_decimal { 0.1 } else { 1.0 };
        let raw = (seed + f64::from(steps) * step_size).max(0.0);
        let next = if self.is_decimal {
            (raw * 100.0).round() / 100.0
        } else {
            raw.round()
        };
        let formatted = format_amount(next);
        if is_min {
            self.edit = TextEdit::new(formatted);
        } else {
            self.max_edit = TextEdit::new(formatted);
        }
        if self.mode == ModFilterMode::Off {
            self.mode = ModFilterMode::Include;
        }
        true
    }

    /// Converts the active chip state into a `trade2` [`bargain_trade::FilterRange`].
    #[must_use]
    pub fn to_range(&self) -> Option<bargain_trade::FilterRange> {
        if self.mode == ModFilterMode::Off {
            return None;
        }
        if self.is_range {
            let min = parse_optional_f64(&self.edit.text);
            let max = parse_optional_f64(&self.max_edit.text);
            if min.is_none() && max.is_none() {
                return None;
            }
            return Some(bargain_trade::FilterRange { min, max });
        }
        let val = parse_optional_f64(&self.edit.text)?;
        match (self.mode, self.invert_include_max) {
            (ModFilterMode::Off, _) => None,
            (ModFilterMode::Include, false) | (ModFilterMode::Exclude, true) => {
                Some(bargain_trade::FilterRange {
                    min: Some(val),
                    max: None,
                })
            }
            (ModFilterMode::Exclude, false) | (ModFilterMode::Include, true) => {
                Some(bargain_trade::FilterRange {
                    min: None,
                    max: Some(val),
                })
            }
        }
    }
}

fn suggest_max_bound(
    value: f64,
    tolerance: f64,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
) -> f64 {
    let frac = 1.0 - tolerance.clamp(0.0, 1.0);
    let is_decimal = (value - value.round()).abs() > 1e-6;
    let raw = if value >= 0.0 {
        value * (1.0 + frac)
    } else {
        value * (1.0 - frac)
    };
    let mut suggested = if is_decimal {
        (raw * 100.0).ceil() / 100.0
    } else {
        raw.ceil()
    };
    if let Some(lo) = min_bound {
        suggested = suggested.max(lo);
    }
    if let Some(hi) = max_bound {
        suggested = suggested.min(hi);
    }
    suggested
}

fn numeric_include_default(nonzero: Option<f64>, tolerance: f64, is_decimal: bool) -> f64 {
    nonzero.map_or(1.0, |v| {
        if is_decimal {
            let tol = if tolerance.is_finite() {
                tolerance.clamp(0.5, 1.0)
            } else {
                0.9
            };
            ((v * tol).max(0.0) * 100.0).round() / 100.0
        } else {
            bargain_parser::suggest_min_value(v, tolerance)
                .max(0.0)
                .round()
        }
    })
}

const fn cycle_defence_mode(current: ModFilterMode, has_nonzero: bool) -> ModFilterMode {
    if has_nonzero {
        match current {
            ModFilterMode::Include => ModFilterMode::Off,
            ModFilterMode::Off => ModFilterMode::Exclude,
            ModFilterMode::Exclude => ModFilterMode::Include,
        }
    } else {
        match current {
            ModFilterMode::Off => ModFilterMode::Exclude,
            ModFilterMode::Exclude => ModFilterMode::Include,
            ModFilterMode::Include => ModFilterMode::Off,
        }
    }
}

const fn toggle_defence_exclude(current: ModFilterMode) -> ModFilterMode {
    if matches!(current, ModFilterMode::Exclude) {
        ModFilterMode::Off
    } else {
        ModFilterMode::Exclude
    }
}

/// Toggleable item-level filters shown above the modifier list.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent orthogonal filter toggles in the price-check header"
)]
pub struct ItemFilterToggles {
    pub listing_status: String,
    pub rarity_filter: RarityFilter,
    pub match_base_type: bool,
    pub q20_normalized: bool,
    pub ilvl: NumericFilterField,
    pub req_lvl: NumericFilterField,
    pub armour: NumericFilterField,
    pub evasion: NumericFilterField,
    pub energy_shield: NumericFilterField,
    pub total_dps: NumericFilterField,
    pub phys_dps: NumericFilterField,
    pub ele_dps: NumericFilterField,
    pub aps: NumericFilterField,
    pub crit: NumericFilterField,
    pub reload_time: NumericFilterField,
    pub block: NumericFilterField,
    pub rune_sockets: NumericFilterField,
    pub map_tier: NumericFilterField,
    pub map_packsize: NumericFilterField,
    pub map_iir: NumericFilterField,
    pub map_revives: NumericFilterField,
    pub match_spirit: bool,
    pub corrupted_filter: CorruptedFilter,
    pub collapse_sellers: bool,
    pub indexed_age: Option<String>,
    pub exact_values: bool,
    pub range_tolerance: f64,
    pub min_roll_tolerance: f64,
}

impl ItemFilterToggles {
    /// Picks conservative default toggles for a freshly copied PoE 2 item.
    #[must_use]
    pub fn for_item(item: &ParsedItem, tolerance: f64, listing_status: &str) -> Self {
        let tol = if tolerance.is_finite() {
            tolerance.clamp(0.5, 1.0)
        } else {
            0.9
        };
        let exact_values = tol >= 1.0 - 1e-6;
        let range_tolerance = if exact_values { 0.9 } else { tol };
        let modifiable = item.is_modifiable();
        let q = item.quality;
        let ar_q20 = item.armour.armour_q20(q, modifiable);
        let evasion_q20 = item.armour.evasion_q20(q, modifiable);
        let shield_q20 = item.armour.energy_shield_q20(q, modifiable);
        let pdps_q20 = item.weapon.physical_dps_q20(q, modifiable);
        let total_dps_q20 = item.weapon.total_dps_q20(q, modifiable);
        let has_scalable =
            ar_q20.is_some() || evasion_q20.is_some() || shield_q20.is_some() || pdps_q20.is_some();
        let q20_normalized = modifiable && q.unwrap_or(0) < 20 && has_scalable;

        let mut map_tier = NumericFilterField::new_level(item.waystone.tier, true);
        if let Some(tier) = item.waystone.tier {
            map_tier.max_edit = TextEdit::new(tier.to_string());
        }

        let opt_num = |val, dec, inv| NumericFilterField::new_numeric(val, tol, false, dec, inv);
        let opt_u32 = |val: Option<u32>, t| {
            NumericFilterField::new_numeric(val.map(f64::from), t, false, false, false)
        };
        Self {
            listing_status: normalize_listing_status(listing_status).to_owned(),
            rarity_filter: RarityFilter::default_for_rarity(item.rarity),
            match_base_type: matches!(
                item.rarity,
                Some(
                    bargain_parser::Rarity::Unique
                        | bargain_parser::Rarity::Normal
                        | bargain_parser::Rarity::Currency
                        | bargain_parser::Rarity::Gem
                )
            ),
            q20_normalized,
            ilvl: NumericFilterField::new_level(item.item_level, true),
            req_lvl: NumericFilterField::new_level(item.requirements.level, false),
            armour: NumericFilterField::new_defence(ar_q20, tol),
            evasion: NumericFilterField::new_defence(evasion_q20, tol),
            energy_shield: NumericFilterField::new_defence(shield_q20, tol),
            total_dps: NumericFilterField::new_numeric(total_dps_q20, tol, true, false, false),
            phys_dps: opt_num(pdps_q20, false, false),
            ele_dps: opt_num(item.weapon.elemental_dps(), false, false),
            aps: opt_num(item.weapon.attacks_per_second, true, false),
            crit: opt_num(item.weapon.crit_chance, true, false),
            reload_time: opt_num(item.weapon.reload_time, true, true),
            block: opt_num(item.armour.block_chance, true, false),
            rune_sockets: opt_u32(item.augment_sockets, 1.0),
            map_tier,
            map_packsize: opt_u32(item.waystone.pack_size, tol),
            map_iir: opt_u32(item.waystone.item_rarity, tol),
            map_revives: opt_u32(item.waystone.revives, 1.0),
            match_spirit: item.armour.spirit.is_some(),
            corrupted_filter: if item.flags.corrupted {
                CorruptedFilter::Yes
            } else {
                CorruptedFilter::Any
            },
            collapse_sellers: true,
            indexed_age: None,
            exact_values,
            range_tolerance,
            min_roll_tolerance: tol,
        }
    }

    /// Returns a mutable reference to the numeric chip field matching `kind`.
    pub fn field_mut(&mut self, kind: NumericFilterKind) -> &mut NumericFilterField {
        match kind {
            NumericFilterKind::Ilvl => &mut self.ilvl,
            NumericFilterKind::ReqLevel => &mut self.req_lvl,
            NumericFilterKind::Armour => &mut self.armour,
            NumericFilterKind::Evasion => &mut self.evasion,
            NumericFilterKind::EnergyShield => &mut self.energy_shield,
            NumericFilterKind::TotalDps => &mut self.total_dps,
            NumericFilterKind::PhysDps => &mut self.phys_dps,
            NumericFilterKind::EleDps => &mut self.ele_dps,
            NumericFilterKind::Aps => &mut self.aps,
            NumericFilterKind::Crit => &mut self.crit,
            NumericFilterKind::ReloadTime => &mut self.reload_time,
            NumericFilterKind::Block => &mut self.block,
            NumericFilterKind::RuneSockets => &mut self.rune_sockets,
            NumericFilterKind::MapTier => &mut self.map_tier,
            NumericFilterKind::MapPacksize => &mut self.map_packsize,
            NumericFilterKind::MapIir => &mut self.map_iir,
            NumericFilterKind::MapRevives => &mut self.map_revives,
        }
    }

    /// Returns the relative tolerance percentage shown on the `±X%` / `Exact` toggle chip.
    #[must_use]
    pub fn range_percent(&self) -> u32 {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "range_tolerance is clamped to 0.5..=1.0 so percentage lies in 0..=50"
        )]
        let pct = ((1.0 - self.range_tolerance) * 100.0)
            .round()
            .clamp(0.0, 50.0) as u32;
        pct
    }

    #[must_use]
    pub fn to_spec(&self) -> ItemFilterSpec {
        ItemFilterSpec {
            listing_status: self.listing_status.clone(),
            rarity_filter: self.rarity_filter,
            match_base_type: self.match_base_type,
            ilvl_filter: self.ilvl.to_range(),
            req_lvl_filter: self.req_lvl.to_range(),
            armour_filter: self.armour.to_range(),
            evasion_filter: self.evasion.to_range(),
            energy_shield_filter: self.energy_shield.to_range(),
            match_spirit: self.match_spirit,
            dps_filter: self.total_dps.to_range(),
            pdps_filter: self.phys_dps.to_range(),
            edps_filter: self.ele_dps.to_range(),
            aps_filter: self.aps.to_range(),
            crit_filter: self.crit.to_range(),
            reload_filter: self.reload_time.to_range(),
            block_filter: self.block.to_range(),
            rune_sockets_filter: self.rune_sockets.to_range(),
            waystone_tier: self.map_tier.to_range(),
            waystone_packsize: self.map_packsize.to_range(),
            waystone_iir: self.map_iir.to_range(),
            waystone_revives: self.map_revives.to_range(),
            corrupted_filter: self.corrupted_filter,
            collapse_sellers: self.collapse_sellers,
            indexed_age: self.indexed_age.clone(),
            min_roll_tolerance: self.min_roll_tolerance,
        }
    }

    /// Returns an [`ItemFilterSpec`] with `rarity_filter` clamped to match included modifiers.
    #[must_use]
    pub fn to_spec_for_mods(&self, mods: &[ModFilterRow]) -> ItemFilterSpec {
        let mut spec = self.to_spec();
        spec.rarity_filter = effective_rarity_filter(spec.rarity_filter, mods);
        spec
    }
}

/// Returns `(allow_normal, allow_magic)` based on included affix and aggregate pseudo modifiers.
///
/// Non-affix sources (implicits, enchants, corruptions, runes) and empty-affix pseudos are ignored.
#[must_use]
pub fn allowed_non_unique_rarities(mods: &[ModFilterRow]) -> (bool, bool) {
    let mut total = 0usize;
    let mut prefixes = 0usize;
    let mut suffixes = 0usize;
    for row in mods {
        if row.mode != ModFilterMode::Include {
            continue;
        }
        if matches!(
            row.origin,
            ModifierOrigin::Implicit
                | ModifierOrigin::Enchant
                | ModifierOrigin::Corrupted
                | ModifierOrigin::Rune
        ) {
            continue;
        }
        if row.origin == ModifierOrigin::Pseudo && row.affix_slot.is_some() {
            continue;
        }
        total += 1;
        if row.affix_slot == Some(AffixSlot::Prefix) || row.origin == ModifierOrigin::Prefix {
            prefixes += 1;
        } else if row.affix_slot == Some(AffixSlot::Suffix) || row.origin == ModifierOrigin::Suffix
        {
            suffixes += 1;
        }
    }
    let allow_normal = total == 0;
    let allow_magic = prefixes < 2 && suffixes < 2 && total < 3;
    (allow_normal, allow_magic)
}

/// Clamps `Normal` / `Magic` back to `NonUnique` when incompatible with included modifiers.
#[must_use]
pub fn effective_rarity_filter(current: RarityFilter, mods: &[ModFilterRow]) -> RarityFilter {
    let (allow_normal, allow_magic) = allowed_non_unique_rarities(mods);
    if (current == RarityFilter::Normal && !allow_normal)
        || (current == RarityFilter::Magic && !allow_magic)
    {
        RarityFilter::NonUnique
    } else {
        current
    }
}

/// Parses an optional numeric filter input, ignoring empty or non-finite values.
#[must_use]
pub fn parse_optional_f64(raw: &str) -> Option<f64> {
    let trimmed = raw.trim().replace(',', ".");
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}
