//! Smart modifier pre-selection and synthetic pseudo-stat planning for PoE 2 price checks.

use serde::{Deserialize, Serialize};

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use crate::model::ParsedModifier;
use crate::model::{AffixSlot, ParsedItem};
#[cfg(any(test, not(all(target_os = "linux", feature = "blood-engine"))))]
use crate::model::{ItemCategory, ModifierOrigin, Rarity};
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use crate::pseudo::build_aggregate_pseudos;
pub use crate::pseudo::{
    PSEUDO_INC_ES_ID, PSEUDO_INC_MS_ID, PSEUDO_TOTAL_ALL_ATTRS_ID, PSEUDO_TOTAL_ALL_ELE_RES_ID,
    PSEUDO_TOTAL_CHAOS_RES_ID, PSEUDO_TOTAL_DEX_ID, PSEUDO_TOTAL_ELE_RES_ID, PSEUDO_TOTAL_ES_ID,
    PSEUDO_TOTAL_INT_ID, PSEUDO_TOTAL_LIFE_ID, PSEUDO_TOTAL_MANA_ID, PSEUDO_TOTAL_STR_ID,
    PSEUDO_USES_REMAINING_ID,
};

/// Official GGG `trade2` implicit stat ID for Trarthan Cannon crossbows (excluded on regular crossbows).
pub const IMPLICIT_CANNOT_LOAD_AMMO_ID: &str = "implicit.stat_3663551379";

/// User-configured case-insensitive keyword rules applied during [`PreselectMode::Smart`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreselectOverrides {
    pub always_include: Vec<String>,
    pub always_ignore: Vec<String>,
}

impl PreselectOverrides {
    /// Parses comma-separated include and ignore keyword lists into trimmed lowercase terms.
    #[must_use]
    pub fn from_csv(include_csv: &str, ignore_csv: &str) -> Self {
        let parse = |raw: &str| {
            raw.split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        };
        Self {
            always_include: parse(include_csv),
            always_ignore: parse(ignore_csv),
        }
    }
}

/// Official GGG `trade2` pseudo stat ID for open prefix modifier slots.
pub const PSEUDO_EMPTY_PREFIX_ID: &str = "pseudo.pseudo_number_of_empty_prefix_mods";
/// Official GGG `trade2` pseudo stat ID for open suffix modifier slots.
pub const PSEUDO_EMPTY_SUFFIX_ID: &str = "pseudo.pseudo_number_of_empty_suffix_mods";

/// Controls how aggressively modifiers are pre-checked when opening the popup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PreselectMode {
    /// Weighted selection with local-defence de-duplication, rune opt-in, junk suppression,
    /// and synthetic `Pseudo` Total Elemental Resistance.
    #[default]
    Smart,
    /// Selects all resolved modifiers (or variable resolved modifiers on Uniques).
    All,
    /// Starts with every modifier unchecked.
    None,
}

impl PreselectMode {
    /// Parses a persisted setting string, falling back to [`PreselectMode::Smart`].
    #[must_use]
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "all" => Self::All,
            "none" => Self::None,
            _ => Self::Smart,
        }
    }
}

/// Synthetic aggregate modifier (e.g., total elemental resistance or open affix slots).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PseudoModCandidate {
    pub stat_id: String,
    pub text: String,
    pub value: f64,
    pub preselected: bool,
    pub affix_slot: Option<AffixSlot>,
    pub exact_value: bool,
}

/// Output of [`build_preselect_plan`] consumed by the overlay filter state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PreselectPlan {
    /// Parallel to `item.modifiers`; `true` means pre-selected as `Include (+)`.
    pub selected_indices: Vec<bool>,
    /// Synthetic pseudo rows to display above parsed modifiers.
    pub pseudo_mods: Vec<PseudoModCandidate>,
    /// Whether the `ilvl` filter chip should start enabled.
    pub preselect_ilvl: bool,
}

/// Computes initial modifier, pseudo-stat, and `ilvl` selections for a parsed item.
#[must_use]
pub fn build_preselect_plan(item: &ParsedItem, mode: PreselectMode) -> PreselectPlan {
    build_preselect_plan_with_overrides(item, mode, &PreselectOverrides::default())
}

/// Computes initial modifier selections honoring user-configured always-include/ignore rules.
#[must_use]
pub fn build_preselect_plan_with_overrides(
    item: &ParsedItem,
    mode: PreselectMode,
    overrides: &PreselectOverrides,
) -> PreselectPlan {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::preselect_plan(item, mode, overrides)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let mod_count = item.modifiers.len();
        let is_unique = item.rarity == Some(Rarity::Unique);

        let empty_affix_pseudos = build_empty_affix_pseudos(item);

        match mode {
            PreselectMode::None => {
                let mut pseudo_mods = if is_unique {
                    Vec::new()
                } else {
                    build_aggregate_pseudos(item, false).0
                };
                pseudo_mods.extend(empty_affix_pseudos);
                PreselectPlan {
                    selected_indices: vec![false; mod_count],
                    pseudo_mods,
                    preselect_ilvl: false,
                }
            }
            PreselectMode::All => {
                let selected_indices = item
                    .modifiers
                    .iter()
                    .map(|m| {
                        if m.stat_id.is_none() {
                            return false;
                        }
                        if is_unique {
                            let fixed = (item.has_advanced_mods && !m.has_variable_roll())
                                || m.unscalable
                                || m.values.is_empty();
                            !fixed
                        } else {
                            true
                        }
                    })
                    .collect();
                PreselectPlan {
                    selected_indices,
                    pseudo_mods: empty_affix_pseudos,
                    preselect_ilvl: item.item_level.is_some(),
                }
            }
            PreselectMode::Smart => {
                let mut plan = build_smart_plan(item, is_unique, overrides);
                plan.pseudo_mods.extend(empty_affix_pseudos);
                plan
            }
        }
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn build_empty_affix_pseudos(item: &ParsedItem) -> Vec<PseudoModCandidate> {
    let mut out = Vec::new();
    if let Some(n) = item.empty_prefix_count().filter(|&n| n > 0) {
        out.push(PseudoModCandidate {
            stat_id: PSEUDO_EMPTY_PREFIX_ID.to_owned(),
            text: "Empty Prefix Modifier".to_owned(),
            value: f64::from(n),
            preselected: false,
            affix_slot: Some(AffixSlot::Prefix),
            exact_value: true,
        });
    }
    if let Some(n) = item.empty_suffix_count().filter(|&n| n > 0) {
        out.push(PseudoModCandidate {
            stat_id: PSEUDO_EMPTY_SUFFIX_ID.to_owned(),
            text: "Empty Suffix Modifier".to_owned(),
            value: f64::from(n),
            preselected: false,
            affix_slot: Some(AffixSlot::Suffix),
            exact_value: true,
        });
    }
    out
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn matches_any_keyword(lower: &str, keywords: &[String]) -> bool {
    keywords
        .iter()
        .any(|kw| !kw.is_empty() && lower.contains(kw.as_str()))
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn build_smart_plan(
    item: &ParsedItem,
    is_unique: bool,
    overrides: &PreselectOverrides,
) -> PreselectPlan {
    let mod_count = item.modifiers.len();
    if is_unique {
        let selected_indices = item
            .modifiers
            .iter()
            .map(|m| {
                if m.stat_id.is_none() {
                    return false;
                }
                let lower = m.text.to_ascii_lowercase();
                if matches_any_keyword(&lower, &overrides.always_ignore) {
                    return false;
                }
                if matches_any_keyword(&lower, &overrides.always_include) {
                    return true;
                }
                !m.unscalable
                    && m.has_variable_roll()
                    && m.origin != ModifierOrigin::Rune
                    && !(m.origin == ModifierOrigin::Implicit
                        && item.category.is_some_and(ItemCategory::is_jewellery))
            })
            .collect();
        return PreselectPlan {
            selected_indices,
            pseudo_mods: Vec::new(),
            preselect_ilvl: false,
        };
    }

    let (pseudo_mods, covered_by_pseudo) = build_aggregate_pseudos(item, true);
    let mut selected_indices = vec![false; mod_count];

    if item.category == Some(ItemCategory::Waystone) {
        for (idx, m) in item.modifiers.iter().enumerate() {
            if m.stat_id.is_none() || covered_by_pseudo[idx] {
                continue;
            }
            let lower = m.text.to_ascii_lowercase();
            if matches_any_keyword(&lower, &overrides.always_ignore) {
                continue;
            }
            if matches_any_keyword(&lower, &overrides.always_include) {
                selected_indices[idx] = true;
            }
        }
        return PreselectPlan {
            selected_indices,
            pseudo_mods,
            preselect_ilvl: false,
        };
    }

    let preselected_pseudos = pseudo_mods.iter().filter(|p| p.preselected).count();
    let max_picks = 3usize.saturating_sub(preselected_pseudos);
    let min_score = if item.flags.fractured { 5 } else { 3 };
    let has_weapon_dps = item.weapon.total_dps().is_some();
    let mut scored: Vec<(i32, usize)> = item
        .modifiers
        .iter()
        .enumerate()
        .filter_map(|(idx, m)| {
            if m.stat_id.is_none() || covered_by_pseudo[idx] {
                return None;
            }
            let lower = m.text.to_ascii_lowercase();
            if matches_any_keyword(&lower, &overrides.always_ignore) {
                return None;
            }
            if matches_any_keyword(&lower, &overrides.always_include) {
                selected_indices[idx] = true;
                return None;
            }
            let score = score_modifier(m, item.category, has_weapon_dps);
            (score >= min_score).then_some((score, idx))
        })
        .collect();

    // Highest weight first; preserve original item order on ties.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for &(_, idx) in scored.iter().take(max_picks) {
        selected_indices[idx] = true;
    }

    let preselect_ilvl = match item.rarity {
        Some(Rarity::Normal) => item.item_level.is_some(),
        Some(Rarity::Magic) => item.item_level.is_some_and(|lvl| lvl >= 78),
        _ => false,
    };

    PreselectPlan {
        selected_indices,
        pseudo_mods,
        preselect_ilvl,
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn score_modifier(m: &ParsedModifier, category: Option<ItemCategory>, has_weapon_dps: bool) -> i32 {
    if m.origin == ModifierOrigin::Rune {
        return -3;
    }

    if m.origin == ModifierOrigin::Implicit && category.is_some_and(ItemCategory::is_jewellery) {
        return -2;
    }

    let lower = m.text.to_ascii_lowercase();

    if is_junk_mod(&lower) {
        return -2;
    }

    if category.is_some_and(ItemCategory::is_armour_or_shield) && is_local_defence_mod(&lower) {
        return -2;
    }

    if has_weapon_dps && is_local_weapon_mod(&lower) {
        return -2;
    }

    if lower.starts_with("grants skill:")
        || m.stat_id
            .as_deref()
            .is_some_and(|id| id.starts_with("skill."))
    {
        return if m.values.first().is_some_and(|v| v.value >= 19.0) {
            5
        } else {
            0
        };
    }

    let base_score = if is_top_priority_mod(&lower, category) {
        5
    } else if is_core_mod(&lower) {
        3
    } else {
        i32::from(is_secondary_mod(&lower))
    };

    let is_fractured = m.origin == ModifierOrigin::Fractured;
    if base_score == 0 && !is_fractured && m.tier != Some(1) {
        return 0;
    }

    let tier_delta = match m.tier {
        Some(1) => 3,
        Some(2) => 2,
        Some(3) | None => 0,
        Some(4) => -1,
        Some(_) => -3,
    };
    let fractured_bonus = if is_fractured { 4 } else { 0 };
    base_score + tier_delta + fractured_bonus
}

/// Returns `true` when lower numeric values are better on `trade2` (so `max` should be filled
/// instead of `min`), e.g. negative values, crossbow reload time, or increased damage taken.
#[must_use]
pub fn is_negative_better_mod(text: &str, value: f64) -> bool {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::is_negative_better_mod(text, value)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        if value < 0.0 {
            return true;
        }
        let lower = text.to_ascii_lowercase();
        if lower.contains("reload time") {
            return true;
        }
        lower.contains("increased")
            && (lower.contains("damage taken") || lower.contains("mana cost"))
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_local_weapon_mod(lower: &str) -> bool {
    let local_phys = lower.contains("increased physical damage") && !lower.contains("global");
    let local_flat = lower.starts_with("adds ")
        && (lower.contains("physical damage")
            || lower.contains("fire damage")
            || lower.contains("cold damage")
            || lower.contains("lightning damage"))
        && !lower.contains("to attacks")
        && !lower.contains("to spells");
    let local_as = lower.contains("increased attack speed");
    let local_crit = lower.contains("to critical hit chance")
        && !lower.contains("spell")
        && !lower.contains("global");
    local_phys || local_flat || local_as || local_crit
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_junk_mod(lower: &str) -> bool {
    lower.contains("light radius")
        || lower.contains("thorns")
        || lower.contains("stun and block recovery")
        || lower.contains("stun recovery")
        || lower.contains("stun threshold")
        || lower.contains("reduced attribute requirements")
        || lower.contains("per enemy killed")
        || lower.contains("reflects ")
        || lower.contains("charm charges")
        || lower.contains("flask charges")
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_local_defence_mod(lower: &str) -> bool {
    let mentions_defence = lower.contains("armour")
        || lower.contains("evasion rating")
        || lower.contains("energy shield");
    if !mentions_defence || lower.contains("maximum energy shield") {
        // Note: "+X to maximum Energy Shield" on armour IS local in PoE 2, so match it too.
        return lower.contains("to maximum energy shield")
            || lower.contains("increased energy shield");
    }
    lower.contains("increased armour")
        || lower.contains("increased evasion")
        || lower.contains("increased energy shield")
        || lower.contains("to armour")
        || lower.contains("to evasion rating")
        || lower.contains("to maximum energy shield")
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_top_priority_mod(lower: &str, category: Option<ItemCategory>) -> bool {
    if lower.contains("to level of all") && lower.contains("skill") {
        return true;
    }
    if category == Some(ItemCategory::Boots) && lower.contains("movement speed") {
        return true;
    }
    if matches!(
        category,
        Some(ItemCategory::BodyArmour | ItemCategory::Amulet | ItemCategory::Sceptre)
    ) && lower.contains("to spirit")
    {
        return true;
    }
    if matches!(
        category,
        Some(
            ItemCategory::Wand | ItemCategory::Staff | ItemCategory::Sceptre | ItemCategory::Focus
        )
    ) && ((lower.contains("gain") && lower.contains("of damage as extra"))
        || lower.contains("more spell damage")
        || lower.contains("increased cast speed")
        || lower.contains("critical hit chance for spells"))
    {
        return true;
    }
    if category == Some(ItemCategory::Quiver)
        && (lower.contains("increased bow damage")
            || lower.contains("increased attack speed")
            || lower.contains("critical hit chance")
            || lower.starts_with("adds "))
    {
        return true;
    }
    if category == Some(ItemCategory::Jewel)
        && (lower.contains("increased maximum energy shield")
            || lower.contains("critical")
            || lower.contains("increased attack speed")
            || lower.contains("increased cast speed")
            || lower.contains("penetrates"))
    {
        return true;
    }
    false
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_core_mod(lower: &str) -> bool {
    lower.contains("to maximum life")
        || lower.contains("to maximum energy shield")
        || lower.contains("to maximum mana")
        || lower.contains("to chaos resistance")
        || lower.contains("to fire resistance")
        || lower.contains("to cold resistance")
        || lower.contains("to lightning resistance")
        || lower.contains("to all elemental resistances")
        || lower.contains("increased attack speed")
        || lower.contains("increased cast speed")
        || lower.contains("critical hit chance")
        || lower.contains("critical damage bonus")
        || lower.contains("rarity of items found")
        || lower.starts_with("adds ")
        || lower.contains("increased physical damage")
        || lower.contains("increased spell damage")
        || lower.contains("more spell damage")
        || lower.contains("of damage as extra")
        || lower.contains("increased elemental damage")
        || lower.contains("to all attributes")
        || lower.contains("additional projectile")
        || lower.contains("charm slot")
        || lower.contains("movement speed")
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_secondary_mod(lower: &str) -> bool {
    lower.contains("to strength")
        || lower.contains("to dexterity")
        || lower.contains("to intelligence")
        || lower.contains("regeneration per second")
        || lower.contains("leech")
        || lower.contains("block chance")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModValue, ParsedItem, ParsedModifier};

    fn mod_with(
        origin: ModifierOrigin,
        text: &str,
        stat_id: &str,
        val: f64,
        var: bool,
    ) -> ParsedModifier {
        let (min, max) = if var {
            (Some(val - 5.0), Some(val + 5.0))
        } else {
            (Some(val), Some(val))
        };
        ParsedModifier {
            origin,
            affix_slot: None,
            text: text.to_owned(),
            template: text.to_owned(),
            values: vec![ModValue {
                value: val,
                min,
                max,
                is_decimal: false,
            }],
            tier: None,
            name: None,
            stat_id: Some(stat_id.to_owned()),
            alt_stat_ids: Vec::new(),
            stat_text: Some(text.to_owned()),
            unscalable: false,
        }
    }

    #[test]
    fn smart_preselect_synthesizes_ele_res_and_suppresses_rune_local_and_junk() {
        let item = ParsedItem {
            category: Some(ItemCategory::BodyArmour),
            rarity: Some(Rarity::Rare),
            item_level: Some(82),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Rune,
                    "+12% to Fire Resistance",
                    "rune.stat_fire",
                    12.0,
                    false,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "95% increased Armour and Evasion",
                    "explicit.ar_ev",
                    95.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+102 to maximum Life",
                    "explicit.life",
                    102.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+38% to Fire Resistance",
                    "explicit.fire",
                    38.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+29% to Cold Resistance",
                    "explicit.cold",
                    29.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+15% increased Light Radius",
                    "explicit.light",
                    15.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+42 to Spirit",
                    "explicit.spirit",
                    42.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };

        let plan = build_preselect_plan(&item, PreselectMode::Smart);
        assert!(!plan.preselect_ilvl);
        assert_eq!(plan.pseudo_mods.len(), 2);
        let ele = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_ELE_RES_ID)
            .unwrap();
        assert!((ele.value - 79.0).abs() < f64::EPSILON);
        assert!(ele.preselected);
        let life = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_LIFE_ID)
            .unwrap();
        assert!((life.value - 102.0).abs() < f64::EPSILON);
        assert!(life.preselected);
        // Rune off, local defence off, life/res covered by pseudos, junk off; spirit on.
        assert_eq!(
            plan.selected_indices,
            vec![false, false, false, false, false, false, true]
        );
    }

    #[test]
    fn smart_preselect_prioritizes_boots_movement_speed_and_respects_low_ilvl() {
        let item = ParsedItem {
            category: Some(ItemCategory::Boots),
            rarity: Some(Rarity::Rare),
            item_level: Some(68),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "+25 to Strength",
                    "explicit.str",
                    25.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+60 to maximum Life",
                    "explicit.life",
                    60.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "30% increased Movement Speed",
                    "explicit.ms",
                    30.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+20% to Chaos Resistance",
                    "explicit.chaos",
                    20.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+40 to maximum Mana",
                    "explicit.mana",
                    40.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+18% to Block chance",
                    "explicit.block",
                    18.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        let plan = build_preselect_plan(&item, PreselectMode::Smart);
        assert!(!plan.preselect_ilvl);
        let chaos = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_CHAOS_RES_ID)
            .unwrap();
        assert!(chaos.preselected);
        let life = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_LIFE_ID)
            .unwrap();
        // 60 flat Life + 25 Str * 2 = 110
        assert!((life.value - 110.0).abs() < f64::EPSILON);
        assert!(life.preselected);
        let ms = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_INC_MS_ID)
            .unwrap();
        assert!(ms.preselected);
        let mana = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_MANA_ID)
            .unwrap();
        assert!(!mana.preselected);
        let str_p = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_STR_ID)
            .unwrap();
        assert!(!str_p.preselected);
        // 3 preselected pseudos leave 0 slots under max_picks=3 so low-priority Block stays off.
        assert_eq!(
            plan.selected_indices,
            vec![false, false, false, false, false, false]
        );
    }

    #[test]
    fn none_mode_still_exposes_unchecked_aggregate_pseudos() {
        let item = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![mod_with(
                ModifierOrigin::Explicit,
                "+38% to Fire Resistance",
                "explicit.stat_3372524247",
                38.0,
                true,
            )],
            ..ParsedItem::default()
        };
        let plan = build_preselect_plan(&item, PreselectMode::None);
        assert_eq!(plan.selected_indices, vec![false]);
        let ele = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_ELE_RES_ID)
            .unwrap();
        assert!(!ele.preselected);
        assert!((ele.value - 38.0).abs() < f64::EPSILON);
    }

    #[test]
    fn weapon_local_mods_are_suppressed_only_when_total_dps_present() {
        let bow = ParsedItem {
            category: Some(ItemCategory::Bow),
            rarity: Some(Rarity::Rare),
            weapon: crate::model::WeaponStats {
                physical_damage: Some((100.0, 200.0)),
                attacks_per_second: Some(1.5),
                ..crate::model::WeaponStats::default()
            },
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "140% increased Physical Damage",
                    "explicit.phys_inc",
                    140.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "Adds 20 to 40 Fire Damage",
                    "explicit.fire_flat",
                    20.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "18% increased Attack Speed",
                    "explicit.as",
                    18.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+4 to Level of all Projectile Skills",
                    "explicit.proj_lvl",
                    4.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        let bow_plan = build_preselect_plan(&bow, PreselectMode::Smart);
        assert_eq!(bow_plan.selected_indices, vec![false, false, false, true]);

        let wand = ParsedItem {
            category: Some(ItemCategory::Wand),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "80% increased Spell Damage",
                    "explicit.spell_dmg",
                    80.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "18% increased Cast Speed",
                    "explicit.cast_spd",
                    18.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        let wand_plan = build_preselect_plan(&wand, PreselectMode::Smart);
        assert_eq!(wand_plan.selected_indices, vec![true, true]);
    }

    #[test]
    fn real_clipboard_item_aggregates_trade2_stat_ids() {
        let raw = r"Item Class: Rings
Rarity: Rare
Storm Band
Prismatic Ring
--------
Requires: Level 52
--------
Item Level: 79
--------
{ Implicit Modifier — Elemental, Fire, Cold, Lightning, Resistance }
+10(7-10)% to all Elemental Resistances
--------
{ Prefix Modifier Tier: 2 — Life }
+72(70-79) to maximum Life
{ Suffix Modifier Tier: 2 — Resistance }
+36(36-40)% to Fire Resistance
{ Suffix Modifier Tier: 3 — Resistance }
+22(21-25)% to Fire and Chaos Resistances
{ Suffix Modifier Tier: 3 — Attribute }
+25(23-27) to Strength";
        let item = crate::parse_item_default(raw).unwrap();
        let plan = build_preselect_plan(&item, PreselectMode::Smart);
        let ele = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_ELE_RES_ID)
            .unwrap();
        // 10 * 3 + 36 + 22 = 88
        assert!((ele.value - 88.0).abs() < f64::EPSILON);
        assert!(ele.preselected);
        let chaos = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_CHAOS_RES_ID)
            .unwrap();
        assert!((chaos.value - 22.0).abs() < f64::EPSILON);
        assert!(chaos.preselected);
        let life = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_LIFE_ID)
            .unwrap();
        // 72 + 25 * 2 = 122
        assert!((life.value - 122.0).abs() < f64::EPSILON);
        assert!(life.preselected);
        let str_p = plan
            .pseudo_mods
            .iter()
            .find(|p| p.stat_id == PSEUDO_TOTAL_STR_ID)
            .unwrap();
        assert!((str_p.value - 25.0).abs() < f64::EPSILON);
        assert!(!str_p.preselected);
    }

    #[test]
    fn smart_all_and_none_handle_uniques_properly() {
        let unique = ParsedItem {
            category: Some(ItemCategory::Belt),
            rarity: Some(Rarity::Unique),
            item_level: Some(80),
            has_advanced_mods: true,
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "+58 to maximum Mana",
                    "explicit.mana",
                    58.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "Storm Skills have +1 to Limit",
                    "explicit.limit",
                    1.0,
                    false,
                ),
            ],
            ..ParsedItem::default()
        };

        let smart = build_preselect_plan(&unique, PreselectMode::Smart);
        assert_eq!(smart.selected_indices, vec![true, false]);
        assert!(!smart.preselect_ilvl);

        let all = build_preselect_plan(&unique, PreselectMode::All);
        assert_eq!(all.selected_indices, vec![true, false]);
        assert!(all.preselect_ilvl);

        let none = build_preselect_plan(&unique, PreselectMode::None);
        assert_eq!(none.selected_indices, vec![false, false]);
        assert!(!none.preselect_ilvl);
        assert_eq!(none.pseudo_mods, []);
    }

    #[test]
    fn emits_opt_in_exact_empty_prefix_suffix_pseudos_for_all_modes() {
        let open_rare = ParsedItem {
            category: Some(ItemCategory::BodyArmour),
            rarity: Some(Rarity::Rare),
            item_level: Some(80),
            prefix_count: Some(2),
            suffix_count: Some(1),
            modifiers: vec![mod_with(
                ModifierOrigin::Prefix,
                "+100 to maximum Life",
                "explicit.life",
                100.0,
                true,
            )],
            ..ParsedItem::default()
        };

        for mode in [
            PreselectMode::Smart,
            PreselectMode::All,
            PreselectMode::None,
        ] {
            let plan = build_preselect_plan(&open_rare, mode);
            let pre = plan
                .pseudo_mods
                .iter()
                .find(|p| p.stat_id == PSEUDO_EMPTY_PREFIX_ID)
                .unwrap();
            assert_eq!(pre.affix_slot, Some(AffixSlot::Prefix));
            assert!(!pre.preselected);
            assert!(pre.exact_value);
            assert!((pre.value - 1.0).abs() < f64::EPSILON);

            let suf = plan
                .pseudo_mods
                .iter()
                .find(|p| p.stat_id == PSEUDO_EMPTY_SUFFIX_ID)
                .unwrap();
            assert_eq!(suf.affix_slot, Some(AffixSlot::Suffix));
            assert!(!suf.preselected);
            assert!(suf.exact_value);
            assert!((suf.value - 2.0).abs() < f64::EPSILON);
        }

        let full_rare = ParsedItem {
            prefix_count: Some(3),
            suffix_count: Some(3),
            ..open_rare
        };
        let full_plan = build_preselect_plan(&full_rare, PreselectMode::Smart);
        assert!(
            full_plan
                .pseudo_mods
                .iter()
                .all(|p| p.stat_id != PSEUDO_EMPTY_PREFIX_ID && p.stat_id != PSEUDO_EMPTY_SUFFIX_ID)
        );
    }

    #[test]
    fn overrides_and_granted_skill_level_threshold_apply_in_smart_mode() {
        let item = ParsedItem {
            category: Some(ItemCategory::Staff),
            rarity: Some(Rarity::Rare),
            item_level: Some(80),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "Grants Skill: Level 18 Fireball",
                    "skill.fireball",
                    18.0,
                    false,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "Grants Skill: Level 19 Lightning Bolt",
                    "skill.lightning_bolt",
                    19.0,
                    false,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "15% increased Light Radius",
                    "explicit.light",
                    15.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+40 to Spirit",
                    "explicit.spirit",
                    40.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        let overrides = PreselectOverrides::from_csv("light radius", "spirit");
        let plan = build_preselect_plan_with_overrides(&item, PreselectMode::Smart, &overrides);
        // skill 18 < 19 -> off; skill 19 >= 19 -> on; light radius forced on; spirit forced off.
        assert_eq!(plan.selected_indices, vec![false, true, true, false]);
    }

    #[test]
    fn smart_preselect_ilvl_only_for_crafting_bases() {
        let check = |rarity: Rarity, ilvl: u32| {
            let item = ParsedItem {
                category: Some(ItemCategory::Amulet),
                rarity: Some(rarity),
                item_level: Some(ilvl),
                ..ParsedItem::default()
            };
            build_preselect_plan(&item, PreselectMode::Smart).preselect_ilvl
        };
        assert!(check(Rarity::Normal, 82));
        assert!(check(Rarity::Normal, 65));
        assert!(check(Rarity::Magic, 82));
        assert!(!check(Rarity::Magic, 65));
        assert!(!check(Rarity::Rare, 82));
        assert!(!check(Rarity::Unique, 82));
    }

    #[test]
    fn smart_preselect_skips_jewellery_implicits_for_rare_and_unique() {
        let amulet = ParsedItem {
            category: Some(ItemCategory::Amulet),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Implicit,
                    "+15 to Spirit",
                    "implicit.spirit",
                    15.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+3 to Level of all Melee Skills",
                    "explicit.melee",
                    3.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&amulet, PreselectMode::Smart).selected_indices,
            vec![false, true]
        );

        let ring = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Implicit,
                    "15% increased Rarity of Items found",
                    "implicit.rarity",
                    15.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "20% increased Cast Speed",
                    "explicit.cast",
                    20.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&ring, PreselectMode::Smart).selected_indices,
            vec![false, true]
        );

        let mut imp = mod_with(
            ModifierOrigin::Implicit,
            "21% increased Flask Charges gained",
            "implicit.flask",
            21.0,
            true,
        );
        imp.values[0].min = Some(20.0);
        imp.values[0].max = Some(30.0);
        let mut exp = mod_with(
            ModifierOrigin::Explicit,
            "+58 to maximum Mana",
            "explicit.mana",
            58.0,
            true,
        );
        exp.values[0].min = Some(40.0);
        exp.values[0].max = Some(60.0);
        let unique_belt = ParsedItem {
            category: Some(ItemCategory::Belt),
            rarity: Some(Rarity::Unique),
            has_advanced_mods: true,
            modifiers: vec![imp, exp],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&unique_belt, PreselectMode::Smart).selected_indices,
            vec![false, true]
        );
        assert_eq!(
            build_preselect_plan(&unique_belt, PreselectMode::All).selected_indices,
            vec![true, true]
        );

        let body = ParsedItem {
            category: Some(ItemCategory::BodyArmour),
            rarity: Some(Rarity::Rare),
            modifiers: vec![mod_with(
                ModifierOrigin::Implicit,
                "+25 to Spirit",
                "implicit.spirit",
                25.0,
                true,
            )],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&body, PreselectMode::Smart).selected_indices,
            vec![true]
        );
    }

    #[test]
    fn smart_preselect_ranks_tiers_and_skips_low_tier_rolls() {
        let mut t1_life = mod_with(
            ModifierOrigin::Explicit,
            "+115 to maximum Life",
            "explicit.life",
            115.0,
            true,
        );
        t1_life.tier = Some(1);
        let mut t7_mana = mod_with(
            ModifierOrigin::Explicit,
            "+18 to maximum Mana",
            "explicit.mana",
            18.0,
            true,
        );
        t7_mana.tier = Some(7);
        let mut t1_res = mod_with(
            ModifierOrigin::Explicit,
            "+44% to Fire Resistance",
            "explicit.fire",
            44.0,
            true,
        );
        t1_res.tier = Some(1);
        let mut t6_rarity = mod_with(
            ModifierOrigin::Explicit,
            "6% increased Rarity of Items found",
            "explicit.rarity",
            6.0,
            true,
        );
        t6_rarity.tier = Some(6);
        let item = ParsedItem {
            category: Some(ItemCategory::Helmet),
            rarity: Some(Rarity::Rare),
            modifiers: vec![t1_life, t7_mana, t1_res, t6_rarity],
            ..ParsedItem::default()
        };
        let plan = build_preselect_plan(&item, PreselectMode::Smart);
        // Life & Fire Res are covered by pseudos (Life preselected, Fire Res <45% unchecked);
        // T7 Mana and T6 Rarity get penalized below min_score and stay unchecked.
        assert_eq!(plan.selected_indices, vec![false, false, false, false]);

        let mut t1_cast = mod_with(
            ModifierOrigin::Explicit,
            "24% increased Cast Speed",
            "explicit.cast",
            24.0,
            true,
        );
        t1_cast.tier = Some(1);
        let mut t7_crit = mod_with(
            ModifierOrigin::Explicit,
            "12% increased Critical Hit Chance",
            "explicit.crit",
            12.0,
            true,
        );
        t7_crit.tier = Some(7);
        let ring = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![t1_cast, t7_crit],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&ring, PreselectMode::Smart).selected_indices,
            vec![true, false]
        );
    }

    #[test]
    fn smart_preselect_handles_fractured_amulet_like_pandemonium_charm() {
        let mut frac_spirit = mod_with(
            ModifierOrigin::Fractured,
            "+43 to Spirit",
            "fractured.spirit",
            43.0,
            true,
        );
        frac_spirit.tier = Some(2);
        let mut rarity = mod_with(
            ModifierOrigin::Suffix,
            "10% increased Rarity of Items found",
            "explicit.rarity",
            10.0,
            true,
        );
        rarity.tier = Some(3);
        let mut melee_skills = mod_with(
            ModifierOrigin::Suffix,
            "+3 to Level of all Melee Skills",
            "explicit.melee",
            3.0,
            true,
        );
        melee_skills.tier = Some(1);

        let amulet = ParsedItem {
            category: Some(ItemCategory::Amulet),
            rarity: Some(Rarity::Rare),
            flags: crate::model::ItemFlags {
                fractured: true,
                ..crate::model::ItemFlags::default()
            },
            modifiers: vec![frac_spirit, rarity, melee_skills],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&amulet, PreselectMode::Smart).selected_indices,
            vec![true, false, true]
        );
    }

    #[test]
    fn smart_preselect_skips_waystone_explicits_and_prioritizes_caster_staff_mods() {
        let waystone = ParsedItem {
            category: Some(ItemCategory::Waystone),
            rarity: Some(Rarity::Rare),
            modifiers: vec![mod_with(
                ModifierOrigin::Explicit,
                "30% increased Rarity of Items found",
                "explicit.rarity",
                30.0,
                true,
            )],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&waystone, PreselectMode::Smart).selected_indices,
            vec![false]
        );

        let staff = ParsedItem {
            category: Some(ItemCategory::Staff),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "Gain 37% of Damage as Extra Cold Damage",
                    "explicit.extra_cold",
                    37.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "35% more Spell Damage",
                    "explicit.more_spell",
                    35.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+4 to Level of all Spell Skills",
                    "explicit.spell_lvl",
                    4.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+25 to Strength",
                    "explicit.str",
                    25.0,
                    true,
                ),
            ],
            ..ParsedItem::default()
        };
        assert_eq!(
            build_preselect_plan(&staff, PreselectMode::Smart).selected_indices,
            vec![true, true, true, false]
        );
    }

    #[test]
    fn negative_better_mod_detects_inverted_trade2_bounds() {
        assert!(is_negative_better_mod("10% reduced Movement Speed", -10.0));
        assert!(is_negative_better_mod("Reload Time: 1.4 seconds", 1.4));
        assert!(is_negative_better_mod("12% increased Damage taken", 12.0));
        assert!(is_negative_better_mod("15% increased Mana Cost", 15.0));
        assert!(!is_negative_better_mod(
            "15% reduced Attribute Requirements",
            15.0
        ));
        assert!(!is_negative_better_mod("+100 to maximum Life", 100.0));
    }

    #[test]
    fn waystone_and_unique_honor_ignore_precedence_and_include_overrides() {
        let waystone = ParsedItem {
            category: Some(ItemCategory::Waystone),
            rarity: Some(Rarity::Rare),
            modifiers: vec![mod_with(
                ModifierOrigin::Explicit,
                "30% increased Rarity of Items found",
                "explicit.rarity",
                30.0,
                true,
            )],
            ..ParsedItem::default()
        };
        let overlap = PreselectOverrides::from_csv("rarity", "rarity");
        assert_eq!(
            build_preselect_plan_with_overrides(&waystone, PreselectMode::Smart, &overlap)
                .selected_indices,
            vec![false]
        );

        let unique = ParsedItem {
            category: Some(ItemCategory::Belt),
            rarity: Some(Rarity::Unique),
            has_advanced_mods: true,
            modifiers: vec![
                mod_with(
                    ModifierOrigin::Explicit,
                    "+100 to maximum Life",
                    "explicit.life",
                    100.0,
                    true,
                ),
                mod_with(
                    ModifierOrigin::Explicit,
                    "+20 to Spirit",
                    "explicit.spirit",
                    20.0,
                    false,
                ),
            ],
            ..ParsedItem::default()
        };
        let uq_overrides = PreselectOverrides::from_csv("spirit", "life");
        assert_eq!(
            build_preselect_plan_with_overrides(&unique, PreselectMode::Smart, &uq_overrides)
                .selected_indices,
            vec![false, true]
        );
    }
}
