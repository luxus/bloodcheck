//! Stat-ID-based PoE 2 pseudo-stat aggregation backed by Blood `bargain_core`.

use crate::model::ParsedItem;
use crate::preselect::PseudoModCandidate;

/// Official GGG `trade2` pseudo stat ID for combined elemental resistances.
pub const PSEUDO_TOTAL_ELE_RES_ID: &str = "pseudo.pseudo_total_elemental_resistance";
/// Official GGG `trade2` pseudo stat ID for minimum guaranteed resistance across all elements.
pub const PSEUDO_TOTAL_ALL_ELE_RES_ID: &str = "pseudo.pseudo_total_all_elemental_resistances";
/// Official GGG `trade2` pseudo stat ID for combined chaos resistance.
pub const PSEUDO_TOTAL_CHAOS_RES_ID: &str = "pseudo.pseudo_total_chaos_resistance";
/// Official GGG `trade2` pseudo stat ID for combined maximum life (flat + Strength × 2).
pub const PSEUDO_TOTAL_LIFE_ID: &str = "pseudo.pseudo_total_life";
/// Official GGG `trade2` pseudo stat ID for combined maximum mana (flat + Intelligence × 2).
pub const PSEUDO_TOTAL_MANA_ID: &str = "pseudo.pseudo_total_mana";
/// Official GGG `trade2` pseudo stat ID for combined Strength.
pub const PSEUDO_TOTAL_STR_ID: &str = "pseudo.pseudo_total_strength";
/// Official GGG `trade2` pseudo stat ID for combined Dexterity.
pub const PSEUDO_TOTAL_DEX_ID: &str = "pseudo.pseudo_total_dexterity";
/// Official GGG `trade2` pseudo stat ID for combined Intelligence.
pub const PSEUDO_TOTAL_INT_ID: &str = "pseudo.pseudo_total_intelligence";
/// Official GGG `trade2` pseudo stat ID for combined all Attributes.
pub const PSEUDO_TOTAL_ALL_ATTRS_ID: &str = "pseudo.pseudo_total_all_attributes";
/// Official GGG `trade2` pseudo stat ID for global flat maximum Energy Shield.
pub const PSEUDO_TOTAL_ES_ID: &str = "pseudo.pseudo_total_energy_shield";
/// Official GGG `trade2` pseudo stat ID for global increased maximum Energy Shield.
pub const PSEUDO_INC_ES_ID: &str = "pseudo.pseudo_increased_energy_shield";
/// Official GGG `trade2` pseudo stat ID for increased Movement Speed.
pub const PSEUDO_INC_MS_ID: &str = "pseudo.pseudo_increased_movement_speed";
/// Official GGG `trade2` pseudo stat ID for remaining uses on Tablets.
pub const PSEUDO_USES_REMAINING_ID: &str = "pseudo.pseudo_number_of_uses_remaining";

/// Aggregates PoE 2 modifiers into synthetic `pseudo.*` stat candidates and returns a
/// parallel `covered` mask marking raw modifier indices absorbed by an emitted pseudo row.
#[must_use]
pub fn build_aggregate_pseudos(
    item: &ParsedItem,
    preselect: bool,
) -> (Vec<PseudoModCandidate>, Vec<bool>) {
    crate::blood_bridge::aggregate_pseudos(item, preselect)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ItemCategory, ModifierOrigin, ParsedModifier};
    use crate::model::{ModValue, Rarity};

    fn make_mod(origin: ModifierOrigin, stat_id: &str, text: &str, val: f64) -> ParsedModifier {
        ParsedModifier {
            origin,
            affix_slot: None,
            text: text.to_owned(),
            template: text.to_owned(),
            values: vec![ModValue {
                value: val,
                min: Some(val),
                max: Some(val),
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

    fn find_pseudo<'a>(
        pseudos: &'a [PseudoModCandidate],
        stat_id: &str,
    ) -> Option<&'a PseudoModCandidate> {
        pseudos.iter().find(|p| p.stat_id == stat_id)
    }

    #[test]
    fn emits_ele_res_for_single_and_all_ele_and_scales_dual_and_hybrid() {
        let single = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![make_mod(
                ModifierOrigin::Explicit,
                "explicit.stat_3372524247",
                "+38% to Fire Resistance",
                38.0,
            )],
            ..ParsedItem::default()
        };
        let (p, cov) = build_aggregate_pseudos(&single, true);
        let ele = find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID).unwrap();
        assert!((ele.value - 38.0).abs() < f64::EPSILON);
        // Below 45% threshold: emitted for opt-in, not auto-preselected.
        assert!(!ele.preselected);
        assert_eq!(cov, vec![true]);

        let all_ele = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![make_mod(
                ModifierOrigin::Explicit,
                "explicit.stat_2901986750",
                "+12% to all Elemental Resistances",
                12.0,
            )],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&all_ele, true);
        let ele = find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID).unwrap();
        assert!((ele.value - 36.0).abs() < f64::EPSILON);
        assert!(!ele.preselected);

        let dual_and_hybrid = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Implicit,
                    "implicit.stat_2915988346",
                    "+20% to Fire and Cold Resistances",
                    20.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_378817135",
                    "+20% to Fire and Chaos Resistances",
                    20.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, cov) = build_aggregate_pseudos(&dual_and_hybrid, true);
        let ele = find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID).unwrap();
        let chaos = find_pseudo(&p, PSEUDO_TOTAL_CHAOS_RES_ID).unwrap();
        assert!((ele.value - 60.0).abs() < f64::EPSILON);
        assert!(ele.preselected);
        assert!((chaos.value - 20.0).abs() < f64::EPSILON);
        assert!(chaos.preselected);
        assert_eq!(cov, vec![true, true]);
    }

    #[test]
    fn sums_rune_res_with_explicit_and_keeps_rune_only_unchecked() {
        let mixed = ParsedItem {
            category: Some(ItemCategory::BodyArmour),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Rune,
                    "rune.stat_3372524247",
                    "+12% to Fire Resistance",
                    12.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_4220027924",
                    "+30% to Cold Resistance",
                    30.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&mixed, true);
        let ele = find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID).unwrap();
        assert!((ele.value - 42.0).abs() < f64::EPSILON);
        // Below 45% threshold: emitted unchecked.
        assert!(!ele.preselected);

        let rune_only = ParsedItem {
            category: Some(ItemCategory::BodyArmour),
            rarity: Some(Rarity::Rare),
            modifiers: vec![make_mod(
                ModifierOrigin::Rune,
                "rune.stat_3372524247",
                "+12% to Fire Resistance",
                12.0,
            )],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&rune_only, true);
        let ele = find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID).unwrap();
        assert!((ele.value - 12.0).abs() < f64::EPSILON);
        assert!(!ele.preselected);
    }

    #[test]
    fn computes_life_and_mana_with_poe2_attribute_scaling() {
        let life_item = ParsedItem {
            category: Some(ItemCategory::Belt),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_3299347043",
                    "+100 to maximum Life",
                    100.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_4080418644",
                    "+25 to Strength",
                    25.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_1379411836",
                    "+10 to all Attributes",
                    10.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_1050105434",
                    "+60 to maximum Mana",
                    60.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_328541901",
                    "+20 to Intelligence",
                    20.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&life_item, true);
        let life = find_pseudo(&p, PSEUDO_TOTAL_LIFE_ID).unwrap();
        assert!((life.value - 170.0).abs() < f64::EPSILON);
        assert!(life.preselected);
        // Mana: 60 + (20 + 10) * 2 = 120; opt-in because item already has flat Life.
        let mana = find_pseudo(&p, PSEUDO_TOTAL_MANA_ID).unwrap();
        assert!((mana.value - 120.0).abs() < f64::EPSILON);
        assert!(!mana.preselected);

        let no_life = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_4080418644",
                    "+30 to Strength",
                    30.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_1050105434",
                    "+60 to maximum Mana",
                    60.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_328541901",
                    "+20 to Intelligence",
                    20.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&no_life, true);
        assert!(find_pseudo(&p, PSEUDO_TOTAL_LIFE_ID).is_none());
        let mana = find_pseudo(&p, PSEUDO_TOTAL_MANA_ID).unwrap();
        assert!((mana.value - 100.0).abs() < f64::EPSILON);
        assert!(mana.preselected);
    }

    #[test]
    fn attributes_follow_ee2_anti_clutter_and_ms_respects_implicit() {
        let all_only = ParsedItem {
            category: Some(ItemCategory::Amulet),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_1379411836",
                    "+15 to all Attributes",
                    15.0,
                ),
                make_mod(
                    ModifierOrigin::Implicit,
                    "implicit.stat_2250533757",
                    "10% increased Movement Speed",
                    10.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&all_only, true);
        assert!(find_pseudo(&p, PSEUDO_TOTAL_ALL_ATTRS_ID).is_some());
        assert!(find_pseudo(&p, PSEUDO_TOTAL_STR_ID).is_none());
        assert!(find_pseudo(&p, PSEUDO_TOTAL_DEX_ID).is_none());
        assert!(find_pseudo(&p, PSEUDO_TOTAL_INT_ID).is_none());
        let ms = find_pseudo(&p, PSEUDO_INC_MS_ID).unwrap();
        assert!(!ms.preselected);

        let mixed = ParsedItem {
            category: Some(ItemCategory::Boots),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_1379411836",
                    "+10 to all Attributes",
                    10.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_4080418644",
                    "+20 to Strength",
                    20.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_2250533757",
                    "30% increased Movement Speed",
                    30.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&mixed, true);
        assert!(find_pseudo(&p, PSEUDO_TOTAL_ALL_ATTRS_ID).is_none());
        assert!((find_pseudo(&p, PSEUDO_TOTAL_STR_ID).unwrap().value - 30.0).abs() < f64::EPSILON);
        assert!((find_pseudo(&p, PSEUDO_TOTAL_DEX_ID).unwrap().value - 10.0).abs() < f64::EPSILON);
        assert!((find_pseudo(&p, PSEUDO_TOTAL_INT_ID).unwrap().value - 10.0).abs() < f64::EPSILON);
        assert!(find_pseudo(&p, PSEUDO_INC_MS_ID).unwrap().preselected);
    }

    #[test]
    fn tablet_uses_remaining_emits_exact_preselected_pseudo() {
        let tablet = ParsedItem {
            category: Some(ItemCategory::Tablet),
            rarity: Some(Rarity::Magic),
            modifiers: vec![make_mod(
                ModifierOrigin::Implicit,
                "implicit.stat_4041853756",
                "Adds Irradiated to a Map\n10 uses remaining",
                10.0,
            )],
            ..ParsedItem::default()
        };
        let (p, cov) = build_aggregate_pseudos(&tablet, true);
        let uses = find_pseudo(&p, PSEUDO_USES_REMAINING_ID).unwrap();
        assert!((uses.value - 10.0).abs() < f64::EPSILON);
        assert!(uses.preselected);
        assert!(uses.exact_value);
        assert_eq!(cov, vec![true]);
    }

    #[test]
    fn emits_total_all_ele_res_when_all_three_elements_are_covered() {
        let tri_res = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Implicit,
                    "implicit.stat_2901986750",
                    "+10% to all Elemental Resistances",
                    10.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_2915988346",
                    "+20% to Fire and Cold Resistances",
                    20.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_1671376347",
                    "+15% to Lightning Resistance",
                    15.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&tri_res, true);
        let total = find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID).unwrap();
        assert!((total.value - 85.0).abs() < f64::EPSILON);
        let all_ele = find_pseudo(&p, PSEUDO_TOTAL_ALL_ELE_RES_ID).unwrap();
        // 10 all + min(20, 20, 15) = 25
        assert!((all_ele.value - 25.0).abs() < f64::EPSILON);
        assert!(!all_ele.preselected);

        let dual_only = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![make_mod(
                ModifierOrigin::Explicit,
                "explicit.stat_2915988346",
                "+20% to Fire and Cold Resistances",
                20.0,
            )],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&dual_only, true);
        assert!(find_pseudo(&p, PSEUDO_TOTAL_ALL_ELE_RES_ID).is_none());
    }

    #[test]
    fn enforces_practical_pseudo_preselect_thresholds() {
        let low_fire = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![make_mod(
                ModifierOrigin::Explicit,
                "explicit.stat_3372524247",
                "+12% to Fire Resistance",
                12.0,
            )],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&low_fire, true);
        assert!(
            !find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID)
                .unwrap()
                .preselected
        );

        let high_ele = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_3372524247",
                    "+40% to Fire Resistance",
                    40.0,
                ),
                make_mod(
                    ModifierOrigin::Explicit,
                    "explicit.stat_4220027924",
                    "+35% to Cold Resistance",
                    35.0,
                ),
            ],
            ..ParsedItem::default()
        };
        let (p, _) = build_aggregate_pseudos(&high_ele, true);
        assert!(
            find_pseudo(&p, PSEUDO_TOTAL_ELE_RES_ID)
                .unwrap()
                .preselected
        );
    }
}
