//! Smart modifier pre-selection and synthetic pseudo-stat planning for PoE 2 price checks.

use crate::model::{AffixSlot, ItemCategory, ModifierOrigin, ParsedItem, ParsedModifier, Rarity};

/// Official GGG `trade2` pseudo stat ID for combined elemental resistances.
pub const PSEUDO_TOTAL_ELE_RES_ID: &str = "pseudo.pseudo_total_elemental_resistance";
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
#[derive(Clone, Debug, PartialEq)]
pub struct PseudoModCandidate {
    pub stat_id: String,
    pub text: String,
    pub value: f64,
    pub preselected: bool,
    pub affix_slot: Option<AffixSlot>,
    pub exact_value: bool,
}

/// Output of [`build_preselect_plan`] consumed by the overlay filter state.
#[derive(Clone, Debug, PartialEq)]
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
    let mod_count = item.modifiers.len();
    let is_unique = item.rarity == Some(Rarity::Unique);

    let empty_affix_pseudos = build_empty_affix_pseudos(item);

    match mode {
        PreselectMode::None => PreselectPlan {
            selected_indices: vec![false; mod_count],
            pseudo_mods: empty_affix_pseudos,
            preselect_ilvl: false,
        },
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
            let mut plan = build_smart_plan(item, is_unique);
            plan.pseudo_mods.extend(empty_affix_pseudos);
            plan
        }
    }
}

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

fn build_smart_plan(item: &ParsedItem, is_unique: bool) -> PreselectPlan {
    let mod_count = item.modifiers.len();
    if is_unique {
        let selected_indices = item
            .modifiers
            .iter()
            .map(|m| {
                m.stat_id.is_some()
                    && !m.unscalable
                    && m.has_variable_roll()
                    && m.origin != ModifierOrigin::Rune
            })
            .collect();
        return PreselectPlan {
            selected_indices,
            pseudo_mods: Vec::new(),
            preselect_ilvl: false,
        };
    }

    let (pseudo_mods, covered_ele_res) = build_ele_res_pseudo(&item.modifiers);
    let mut selected_indices = vec![false; mod_count];

    let max_picks = if pseudo_mods.is_empty() { 4 } else { 3 };
    let mut scored: Vec<(i32, usize)> = item
        .modifiers
        .iter()
        .enumerate()
        .filter_map(|(idx, m)| {
            if m.stat_id.is_none() || covered_ele_res[idx] {
                return None;
            }
            let score = score_modifier(m, item.category);
            (score > 0).then_some((score, idx))
        })
        .collect();

    // Highest weight first; preserve original item order on ties.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for &(_, idx) in scored.iter().take(max_picks) {
        selected_indices[idx] = true;
    }

    let preselect_ilvl = item.item_level.is_some_and(|lvl| lvl >= 78);

    PreselectPlan {
        selected_indices,
        pseudo_mods,
        preselect_ilvl,
    }
}

fn build_ele_res_pseudo(modifiers: &[ParsedModifier]) -> (Vec<PseudoModCandidate>, Vec<bool>) {
    let mut covered = vec![false; modifiers.len()];
    let mut res_indices = Vec::new();
    let mut total = 0.0;
    let mut saw_all_ele = false;
    let mut saw_single = false;

    for (idx, m) in modifiers.iter().enumerate() {
        if m.origin == ModifierOrigin::Rune || m.stat_id.is_none() {
            continue;
        }
        let Some(val) = m.values.first().map(|v| v.value) else {
            continue;
        };
        if val <= 0.0 {
            continue;
        }
        let lower = m.text.to_ascii_lowercase();
        if lower.contains("to all elemental resistances") {
            total += val * 3.0;
            saw_all_ele = true;
            res_indices.push(idx);
        } else if is_single_elemental_resistance(&lower) {
            total += val;
            saw_single = true;
            res_indices.push(idx);
        }
    }

    let qualifies = (res_indices.len() >= 2 || (saw_single && saw_all_ele)) && total >= 30.0;
    if !qualifies {
        return (Vec::new(), covered);
    }

    for idx in res_indices {
        covered[idx] = true;
    }

    let total_rounded = total.round();
    let pseudo = PseudoModCandidate {
        stat_id: PSEUDO_TOTAL_ELE_RES_ID.to_owned(),
        text: format!("+{total_rounded:.0}% total Elemental Resistance"),
        value: total_rounded,
        preselected: true,
        affix_slot: None,
        exact_value: false,
    };
    (vec![pseudo], covered)
}

fn is_single_elemental_resistance(lower: &str) -> bool {
    (lower.contains("to fire resistance")
        || lower.contains("to cold resistance")
        || lower.contains("to lightning resistance"))
        && !lower.contains("and")
        || lower.contains("to fire and cold resistances")
        || lower.contains("to fire and lightning resistances")
        || lower.contains("to cold and lightning resistances")
}

fn score_modifier(m: &ParsedModifier, category: Option<ItemCategory>) -> i32 {
    if m.origin == ModifierOrigin::Rune {
        return -3;
    }

    let lower = m.text.to_ascii_lowercase();

    if is_junk_mod(&lower) {
        return -2;
    }

    if category.is_some_and(ItemCategory::is_armour_or_shield) && is_local_defence_mod(&lower) {
        return -2;
    }

    if is_top_priority_mod(&lower, category) {
        return 4;
    }

    if is_core_mod(&lower) {
        return 3;
    }

    if is_secondary_mod(&lower) {
        return 1;
    }

    // Unknown resolved mod: neutral, opt-in (avoid over-constraining trade2 searches).
    0
}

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
    false
}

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
        || lower.contains("increased elemental damage")
        || lower.contains("to all attributes")
        || lower.contains("additional projectile")
        || lower.contains("charm slot")
        || lower.contains("movement speed")
}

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
        assert!(plan.preselect_ilvl);
        assert_eq!(plan.pseudo_mods.len(), 1);
        assert_eq!(plan.pseudo_mods[0].stat_id, PSEUDO_TOTAL_ELE_RES_ID);
        assert!((plan.pseudo_mods[0].value - 67.0).abs() < f64::EPSILON);
        assert!(plan.pseudo_mods[0].preselected);
        // Rune off, local defence off, individual covered res off, junk off; life + spirit on.
        assert_eq!(
            plan.selected_indices,
            vec![false, false, true, false, false, false, true]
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
        assert_eq!(plan.pseudo_mods, []);
        // Top 4: MS (+4), Life (+3), Chaos (+3), Mana (+3). Str (+1) and Block (+1) excluded.
        assert_eq!(
            plan.selected_indices,
            vec![false, true, true, true, true, false]
        );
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
            assert_eq!(plan.pseudo_mods.len(), 2);
            let pre = &plan.pseudo_mods[0];
            assert_eq!(pre.stat_id, PSEUDO_EMPTY_PREFIX_ID);
            assert_eq!(pre.affix_slot, Some(AffixSlot::Prefix));
            assert!(!pre.preselected);
            assert!(pre.exact_value);
            assert!((pre.value - 1.0).abs() < f64::EPSILON);

            let suf = &plan.pseudo_mods[1];
            assert_eq!(suf.stat_id, PSEUDO_EMPTY_SUFFIX_ID);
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
        assert_eq!(
            build_preselect_plan(&full_rare, PreselectMode::Smart).pseudo_mods,
            []
        );
    }
}
