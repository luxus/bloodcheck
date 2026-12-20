//! Filter row state, toggle presets, and preference patch helpers for the overlay.

use bargain_parser::{ModifierOrigin, ParsedItem, ParsedModifier, suggest_min_value_bounded};
use bargain_platform::normalize_listing_status;
use rune::TextEdit;

pub use crate::query_builder::{ItemFilterSpec, ModFilterMode, ModFilterSpec};
use crate::theme::format_amount;

/// Interactive modifier filter row displayed inside the price-check popup.
pub struct ModFilterRow {
    pub stat_id: Option<String>,
    pub origin: ModifierOrigin,
    pub text: String,
    pub mode: ModFilterMode,
    pub fixed_roll: bool,
    pub has_value: bool,
    pub base_value: Option<f64>,
    pub roll_min: Option<f64>,
    pub roll_max: Option<f64>,
    pub min_edit: TextEdit,
    pub max_edit: TextEdit,
}

impl ModFilterRow {
    /// Builds a filter row from a parsed modifier, keeping fixed unique rolls unchecked and exact.
    #[must_use]
    pub fn from_parsed(
        modifier: &ParsedModifier,
        is_unique: bool,
        has_advanced_mods: bool,
        tolerance: f64,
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

        let (mode, min_text) = if fixed_roll {
            let exact = first_val
                .map(|v| format_amount(v.value))
                .unwrap_or_default();
            (ModFilterMode::Off, exact)
        } else {
            let suggested = first_val
                .map(|v| format_amount(suggest_min_value_bounded(v.value, tolerance, v.min, v.max)))
                .unwrap_or_default();
            let initial = if modifier.stat_id.is_some() {
                ModFilterMode::Include
            } else {
                ModFilterMode::Off
            };
            (initial, suggested)
        };
        Self {
            stat_id: modifier.stat_id.clone(),
            origin: modifier.origin,
            text: modifier.text.clone(),
            mode,
            fixed_roll,
            has_value,
            base_value,
            roll_min,
            roll_max,
            min_edit: TextEdit::new(min_text),
            max_edit: TextEdit::new(""),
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

    pub(crate) fn to_spec(&self) -> Option<ModFilterSpec> {
        let id = self.stat_id.as_ref()?;
        let (min, max) = if self.has_value {
            (
                parse_optional_f64(&self.min_edit.text),
                parse_optional_f64(&self.max_edit.text),
            )
        } else {
            (None, None)
        };
        Some(ModFilterSpec {
            stat_id: id.clone(),
            mode: self.mode,
            min,
            max,
        })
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

/// Partial immediate preference update sent from Settings controls to the worker thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreferencePatch {
    pub league: Option<String>,
    pub listing_status: Option<String>,
    pub restore_clipboard: Option<bool>,
    pub auto_search_mode: Option<String>,
    pub auto_search_delay_ms: Option<u64>,
    pub stat_fill_mode: Option<String>,
    pub stat_fill_percent: Option<u32>,
    pub primary_currency: Option<String>,
}

/// Individual armour defence stat that can be included (`+`), excluded (`−`, `max: 0`), or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefenceKind {
    Armour,
    Evasion,
    EnergyShield,
}

/// Cycles a defence chip mode on left-click.
///
/// Non-zero stats cycle `Include -> Off -> Exclude -> Include`.
/// Zero stats cycle `Off -> Exclude -> Include -> Off` so one click forces exclusion (`max: 0`).
#[must_use]
pub const fn cycle_defence_mode(current: ModFilterMode, has_nonzero: bool) -> ModFilterMode {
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

/// Directly toggles a defence chip between `Exclude (−)` and `Off` on right-click.
#[must_use]
pub const fn toggle_defence_exclude(current: ModFilterMode) -> ModFilterMode {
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
#[derive(Clone, Debug, PartialEq)]
pub struct ItemFilterToggles {
    pub listing_status: String,
    pub match_base_type: bool,
    pub match_ilvl: bool,
    pub armour_mode: ModFilterMode,
    pub evasion_mode: ModFilterMode,
    pub energy_shield_mode: ModFilterMode,
    pub match_spirit: bool,
    pub match_dps: bool,
    pub match_corrupted: bool,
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
        let initial_mode = |val: Option<u32>| {
            if val.is_some_and(|v| v > 0) {
                ModFilterMode::Include
            } else {
                ModFilterMode::Off
            }
        };
        Self {
            listing_status: normalize_listing_status(listing_status).to_owned(),
            match_base_type: matches!(
                item.rarity,
                Some(
                    bargain_parser::Rarity::Unique
                        | bargain_parser::Rarity::Normal
                        | bargain_parser::Rarity::Currency
                        | bargain_parser::Rarity::Gem
                )
            ),
            match_ilvl: item.item_level.is_some(),
            armour_mode: initial_mode(item.armour.armour),
            evasion_mode: initial_mode(item.armour.evasion),
            energy_shield_mode: initial_mode(item.armour.energy_shield),
            match_spirit: item.armour.spirit.is_some(),
            match_dps: item.weapon.total_dps().is_some(),
            match_corrupted: item.flags.corrupted,
            min_roll_tolerance: tol,
        }
    }

    #[must_use]
    pub fn to_spec(&self) -> ItemFilterSpec {
        ItemFilterSpec {
            listing_status: self.listing_status.clone(),
            match_base_type: self.match_base_type,
            match_ilvl: self.match_ilvl,
            armour_mode: self.armour_mode,
            evasion_mode: self.evasion_mode,
            energy_shield_mode: self.energy_shield_mode,
            match_spirit: self.match_spirit,
            match_dps: self.match_dps,
            match_corrupted: self.match_corrupted,
            min_roll_tolerance: self.min_roll_tolerance,
        }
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
