//! Stat-ID-based PoE 2 pseudo-stat aggregation matching `trade2`, Exiled Exchange 2, and Sidekick.

use crate::model::ParsedItem;
#[cfg(any(test, not(all(target_os = "linux", feature = "blood-engine"))))]
use crate::model::{ItemCategory, ModifierOrigin, ParsedModifier};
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

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PseudoKind {
    AllEleRes,
    FireColdRes,
    FireLightRes,
    ColdLightRes,
    FireRes,
    ColdRes,
    LightRes,
    FireChaosRes,
    ColdChaosRes,
    LightChaosRes,
    ChaosRes,
    FlatLife,
    FlatMana,
    Str,
    Dex,
    Int,
    StrDex,
    StrInt,
    DexInt,
    AllAttrs,
    GlobalFlatEs,
    IncMaxEs,
    MovementSpeed,
    TabletUsesRemaining,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent orthogonal source flags across pseudo stat buckets"
)]
#[derive(Default)]
struct PseudoAccumulator {
    ele_total: f64,
    all_ele_total: f64,
    fire_total: f64,
    cold_total: f64,
    light_total: f64,
    ele_has_non_rune: bool,
    ele_indices: Vec<usize>,

    chaos_total: f64,
    chaos_has_non_rune: bool,
    chaos_indices: Vec<usize>,

    flat_life_total: f64,
    flat_life_has_source: bool,
    flat_life_has_non_rune: bool,
    flat_life_indices: Vec<usize>,

    flat_mana_total: f64,
    flat_mana_has_source: bool,
    flat_mana_has_non_rune: bool,
    flat_mana_indices: Vec<usize>,

    str_total: f64,
    dex_total: f64,
    int_total: f64,
    all_attrs_total: f64,
    attr_indices: Vec<usize>,

    global_es_total: f64,
    global_es_has_non_rune: bool,
    global_es_indices: Vec<usize>,

    inc_es_total: f64,
    inc_es_has_non_rune: bool,
    inc_es_indices: Vec<usize>,

    ms_total: f64,
    ms_has_non_implicit_non_rune: bool,
    ms_indices: Vec<usize>,

    uses_total: f64,
    uses_indices: Vec<usize>,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
impl PseudoAccumulator {
    fn record_ele(&mut self, idx: usize, val: f64, non_rune: bool, mask: u8) {
        let count = f64::from(mask.count_ones());
        self.ele_total += val * count;
        if mask == 0b111 {
            self.all_ele_total += val;
        } else {
            if mask & 0b001 != 0 {
                self.fire_total += val;
            }
            if mask & 0b010 != 0 {
                self.cold_total += val;
            }
            if mask & 0b100 != 0 {
                self.light_total += val;
            }
        }
        self.ele_has_non_rune |= non_rune;
        self.ele_indices.push(idx);
    }

    fn record_chaos(&mut self, idx: usize, val: f64, non_rune: bool) {
        self.chaos_total += val;
        self.chaos_has_non_rune |= non_rune;
        self.chaos_indices.push(idx);
    }

    fn record(&mut self, idx: usize, kind: PseudoKind, val: f64, origin: ModifierOrigin) {
        let non_rune = origin != ModifierOrigin::Rune;
        let non_implicit_non_rune = non_rune && origin != ModifierOrigin::Implicit;

        match kind {
            PseudoKind::AllEleRes => self.record_ele(idx, val, non_rune, 0b111),
            PseudoKind::FireColdRes => self.record_ele(idx, val, non_rune, 0b011),
            PseudoKind::FireLightRes => self.record_ele(idx, val, non_rune, 0b101),
            PseudoKind::ColdLightRes => self.record_ele(idx, val, non_rune, 0b110),
            PseudoKind::FireRes => self.record_ele(idx, val, non_rune, 0b001),
            PseudoKind::ColdRes => self.record_ele(idx, val, non_rune, 0b010),
            PseudoKind::LightRes => self.record_ele(idx, val, non_rune, 0b100),
            PseudoKind::FireChaosRes => {
                self.record_ele(idx, val, non_rune, 0b001);
                self.record_chaos(idx, val, non_rune);
            }
            PseudoKind::ColdChaosRes => {
                self.record_ele(idx, val, non_rune, 0b010);
                self.record_chaos(idx, val, non_rune);
            }
            PseudoKind::LightChaosRes => {
                self.record_ele(idx, val, non_rune, 0b100);
                self.record_chaos(idx, val, non_rune);
            }
            PseudoKind::ChaosRes => self.record_chaos(idx, val, non_rune),
            PseudoKind::FlatLife => {
                self.flat_life_total += val;
                self.flat_life_has_source = true;
                self.flat_life_has_non_rune |= non_rune;
                self.flat_life_indices.push(idx);
            }
            PseudoKind::FlatMana => {
                self.flat_mana_total += val;
                self.flat_mana_has_source = true;
                self.flat_mana_has_non_rune |= non_rune;
                self.flat_mana_indices.push(idx);
            }
            PseudoKind::Str => {
                self.str_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::Dex => {
                self.dex_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::Int => {
                self.int_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::StrDex => {
                self.str_total += val;
                self.dex_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::StrInt => {
                self.str_total += val;
                self.int_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::DexInt => {
                self.dex_total += val;
                self.int_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::AllAttrs => {
                self.all_attrs_total += val;
                self.str_total += val;
                self.dex_total += val;
                self.int_total += val;
                self.attr_indices.push(idx);
            }
            PseudoKind::GlobalFlatEs => {
                self.global_es_total += val;
                self.global_es_has_non_rune |= non_rune;
                self.global_es_indices.push(idx);
            }
            PseudoKind::IncMaxEs => {
                self.inc_es_total += val;
                self.inc_es_has_non_rune |= non_rune;
                self.inc_es_indices.push(idx);
            }
            PseudoKind::MovementSpeed => {
                self.ms_total += val;
                self.ms_has_non_implicit_non_rune |= non_implicit_non_rune;
                self.ms_indices.push(idx);
            }
            PseudoKind::TabletUsesRemaining => {
                self.uses_total += val;
                self.uses_indices.push(idx);
            }
        }
    }

    fn emit_resistances(
        &self,
        preselect: bool,
        out: &mut Vec<PseudoModCandidate>,
        covered: &mut [bool],
    ) {
        if self.ele_total > 0.0 {
            let val = self.ele_total.round();
            out.push(pseudo_candidate(
                PSEUDO_TOTAL_ELE_RES_ID,
                format!("+{val:.0}% total Elemental Resistance"),
                val,
                preselect && self.ele_has_non_rune && val >= 45.0,
                false,
            ));
            let min_all = (self.all_ele_total
                + self.fire_total.min(self.cold_total).min(self.light_total))
            .round();
            if min_all > 0.0 {
                out.push(pseudo_candidate(
                    PSEUDO_TOTAL_ALL_ELE_RES_ID,
                    format!("+{min_all:.0}% total to all Elemental Resistances"),
                    min_all,
                    false,
                    false,
                ));
            }
            mark_covered(covered, &self.ele_indices);
        }

        if self.chaos_total > 0.0 {
            let val = self.chaos_total.round();
            out.push(pseudo_candidate(
                PSEUDO_TOTAL_CHAOS_RES_ID,
                format!("+{val:.0}% total to Chaos Resistance"),
                val,
                preselect && self.chaos_has_non_rune && val >= 15.0,
                false,
            ));
            mark_covered(covered, &self.chaos_indices);
        }
    }

    fn emit(
        self,
        item: &ParsedItem,
        preselect: bool,
        covered: &mut [bool],
    ) -> Vec<PseudoModCandidate> {
        let mut out = Vec::new();
        let is_armour = item.category.is_some_and(ItemCategory::is_armour_or_shield);
        let is_tablet = item.category == Some(ItemCategory::Tablet);

        self.emit_resistances(preselect, &mut out, covered);

        if self.flat_life_has_source {
            let total = (self.flat_life_total + self.str_total * 2.0).round();
            if total > 0.0 {
                out.push(pseudo_candidate(
                    PSEUDO_TOTAL_LIFE_ID,
                    format!("+{total:.0} total maximum Life"),
                    total,
                    preselect && self.flat_life_has_non_rune && total >= 60.0,
                    false,
                ));
                mark_covered(covered, &self.flat_life_indices);
            }
        }

        if self.flat_mana_has_source {
            let total = (self.flat_mana_total + self.int_total * 2.0).round();
            if total > 0.0 {
                out.push(pseudo_candidate(
                    PSEUDO_TOTAL_MANA_ID,
                    format!("+{total:.0} total maximum Mana"),
                    total,
                    preselect
                        && self.flat_mana_has_non_rune
                        && !self.flat_life_has_source
                        && total >= 70.0,
                    false,
                ));
                mark_covered(covered, &self.flat_mana_indices);
            }
        }

        if !is_armour && self.global_es_total > 0.0 {
            let val = self.global_es_total.round();
            out.push(pseudo_candidate(
                PSEUDO_TOTAL_ES_ID,
                format!("+{val:.0} total maximum Energy Shield"),
                val,
                preselect && self.global_es_has_non_rune && val >= 30.0,
                false,
            ));
            mark_covered(covered, &self.global_es_indices);
        }

        if self.inc_es_total > 0.0 {
            let val = self.inc_es_total.round();
            out.push(pseudo_candidate(
                PSEUDO_INC_ES_ID,
                format!("{val:.0}% total increased maximum Energy Shield"),
                val,
                preselect && self.inc_es_has_non_rune && val >= 15.0,
                false,
            ));
            mark_covered(covered, &self.inc_es_indices);
        }

        if self.ms_total > 0.0 {
            let val = self.ms_total.round();
            out.push(pseudo_candidate(
                PSEUDO_INC_MS_ID,
                format!("{val:.0}% increased Movement Speed"),
                val,
                preselect && self.ms_has_non_implicit_non_rune && val >= 20.0,
                false,
            ));
            mark_covered(covered, &self.ms_indices);
        }

        self.emit_attributes(&mut out, covered);

        if is_tablet && self.uses_total > 0.0 {
            let val = self.uses_total.round();
            out.push(pseudo_candidate(
                PSEUDO_USES_REMAINING_ID,
                format!("{val:.0} uses remaining"),
                val,
                preselect,
                true,
            ));
            mark_covered(covered, &self.uses_indices);
        }

        out
    }

    fn emit_attributes(&self, out: &mut Vec<PseudoModCandidate>, covered: &mut [bool]) {
        let only_all_attrs = self.all_attrs_total > 0.0
            && (self.str_total - self.all_attrs_total).abs() < 1e-6
            && (self.dex_total - self.all_attrs_total).abs() < 1e-6
            && (self.int_total - self.all_attrs_total).abs() < 1e-6;
        if only_all_attrs {
            let val = self.all_attrs_total.round();
            out.push(pseudo_candidate(
                PSEUDO_TOTAL_ALL_ATTRS_ID,
                format!("+{val:.0} total to all Attributes"),
                val,
                false,
                false,
            ));
            mark_covered(covered, &self.attr_indices);
            return;
        }

        let mut emitted_attr = false;
        for (stat_id, label, raw) in [
            (PSEUDO_TOTAL_STR_ID, "Strength", self.str_total),
            (PSEUDO_TOTAL_DEX_ID, "Dexterity", self.dex_total),
            (PSEUDO_TOTAL_INT_ID, "Intelligence", self.int_total),
        ] {
            if raw > 0.0 {
                let val = raw.round();
                out.push(pseudo_candidate(
                    stat_id,
                    format!("+{val:.0} total to {label}"),
                    val,
                    false,
                    false,
                ));
                emitted_attr = true;
            }
        }
        if emitted_attr {
            mark_covered(covered, &self.attr_indices);
        }
    }
}

/// Aggregates PoE 2 modifiers into synthetic `pseudo.*` stat candidates and returns a
/// parallel `covered` mask marking raw modifier indices absorbed by an emitted pseudo row.
#[must_use]
pub fn build_aggregate_pseudos(
    item: &ParsedItem,
    preselect: bool,
) -> (Vec<PseudoModCandidate>, Vec<bool>) {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::aggregate_pseudos(item, preselect)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let is_armour = item.category.is_some_and(ItemCategory::is_armour_or_shield);
        let mut covered = vec![false; item.modifiers.len()];
        let mut acc = PseudoAccumulator::default();

        for (idx, m) in item.modifiers.iter().enumerate() {
            let Some(val) = m.values.first().map(|v| v.value) else {
                continue;
            };
            if !val.is_finite() || val <= 0.0 {
                continue;
            }
            if let Some(kind) = classify_pseudo_stat(m, is_armour) {
                acc.record(idx, kind, val, m.origin);
            }
        }

        let pseudos = acc.emit(item, preselect, &mut covered);
        (pseudos, covered)
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn classify_pseudo_stat(m: &ParsedModifier, is_armour: bool) -> Option<PseudoKind> {
    let stat_id = m.stat_id.as_deref()?;
    if stat_id.starts_with("sanctum.") {
        return None;
    }
    let suffix = stat_id.split_once('.').map_or(stat_id, |(_, rest)| rest);

    if let Some(kind) = classify_by_stat_suffix(suffix) {
        return Some(kind);
    }

    // Real GGG IDs are strictly `stat_<digits>`; only fall back to text matching for synthetic IDs.
    if suffix
        .strip_prefix("stat_")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }

    classify_by_text(&m.text.to_ascii_lowercase(), is_armour)
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn classify_by_stat_suffix(suffix: &str) -> Option<PseudoKind> {
    match suffix {
        "stat_2901986750" => Some(PseudoKind::AllEleRes),
        "stat_2915988346" => Some(PseudoKind::FireColdRes),
        "stat_3441501978" => Some(PseudoKind::FireLightRes),
        "stat_4277795662" => Some(PseudoKind::ColdLightRes),
        "stat_3372524247" => Some(PseudoKind::FireRes),
        "stat_4220027924" => Some(PseudoKind::ColdRes),
        "stat_1671376347" => Some(PseudoKind::LightRes),
        "stat_378817135" => Some(PseudoKind::FireChaosRes),
        "stat_3393628375" => Some(PseudoKind::ColdChaosRes),
        "stat_3465022881" => Some(PseudoKind::LightChaosRes),
        "stat_2923486259" => Some(PseudoKind::ChaosRes),
        "stat_3299347043" => Some(PseudoKind::FlatLife),
        "stat_1050105434" => Some(PseudoKind::FlatMana),
        "stat_4080418644" => Some(PseudoKind::Str),
        "stat_3261801346" => Some(PseudoKind::Dex),
        "stat_328541901" => Some(PseudoKind::Int),
        "stat_538848803" => Some(PseudoKind::StrDex),
        "stat_1535626285" => Some(PseudoKind::StrInt),
        "stat_2300185227" => Some(PseudoKind::DexInt),
        "stat_1379411836" | "stat_2897413282" => Some(PseudoKind::AllAttrs),
        "stat_3489782002" => Some(PseudoKind::GlobalFlatEs),
        "stat_2482852589" => Some(PseudoKind::IncMaxEs),
        "stat_2250533757" => Some(PseudoKind::MovementSpeed),
        "stat_4041853756" | "stat_2219129443" | "stat_3879011313" | "stat_3376302538"
        | "stat_1714888636" | "stat_3166002380" | "stat_2369421690" | "stat_3035440454" => {
            Some(PseudoKind::TabletUsesRemaining)
        }
        _ => None,
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn classify_by_text(lower: &str, is_armour: bool) -> Option<PseudoKind> {
    if lower.contains("bonded:")
        || lower.contains("allies")
        || lower.contains("companions")
        || lower.contains("abyssal wasting")
        || lower.contains("(local)")
    {
        return None;
    }

    if lower.contains("to all elemental resistances") {
        Some(PseudoKind::AllEleRes)
    } else if lower.contains("to fire and cold resistances") {
        Some(PseudoKind::FireColdRes)
    } else if lower.contains("to fire and lightning resistances") {
        Some(PseudoKind::FireLightRes)
    } else if lower.contains("to cold and lightning resistances") {
        Some(PseudoKind::ColdLightRes)
    } else if lower.contains("to fire and chaos resistances") {
        Some(PseudoKind::FireChaosRes)
    } else if lower.contains("to cold and chaos resistances") {
        Some(PseudoKind::ColdChaosRes)
    } else if lower.contains("to lightning and chaos resistances") {
        Some(PseudoKind::LightChaosRes)
    } else if lower.contains("to fire resistance") && !lower.contains("and") {
        Some(PseudoKind::FireRes)
    } else if lower.contains("to cold resistance") && !lower.contains("and") {
        Some(PseudoKind::ColdRes)
    } else if lower.contains("to lightning resistance") && !lower.contains("and") {
        Some(PseudoKind::LightRes)
    } else if lower.contains("to chaos resistance") && !lower.contains("and") {
        Some(PseudoKind::ChaosRes)
    } else if lower.contains("to maximum life")
        && !lower.contains("converted")
        && !lower.contains("lose")
        && !lower.contains('%')
    {
        Some(PseudoKind::FlatLife)
    } else if lower.contains("to maximum mana") && !lower.contains('%') {
        Some(PseudoKind::FlatMana)
    } else if lower.contains("to all attributes") {
        Some(PseudoKind::AllAttrs)
    } else if lower.contains("to strength and dexterity") {
        Some(PseudoKind::StrDex)
    } else if lower.contains("to strength and intelligence") {
        Some(PseudoKind::StrInt)
    } else if lower.contains("to dexterity and intelligence") {
        Some(PseudoKind::DexInt)
    } else if lower.contains("to strength")
        && !lower.contains("and")
        && !lower.contains("requirements")
    {
        Some(PseudoKind::Str)
    } else if lower.contains("to dexterity")
        && !lower.contains("and")
        && !lower.contains("requirements")
    {
        Some(PseudoKind::Dex)
    } else if lower.contains("to intelligence")
        && !lower.contains("and")
        && !lower.contains("requirements")
    {
        Some(PseudoKind::Int)
    } else if lower.contains("increased maximum energy shield") {
        Some(PseudoKind::IncMaxEs)
    } else if !is_armour && lower.contains("to maximum energy shield") {
        Some(PseudoKind::GlobalFlatEs)
    } else if lower.contains("increased movement speed") {
        Some(PseudoKind::MovementSpeed)
    } else if lower.contains("use remaining") || lower.contains("uses remaining") {
        Some(PseudoKind::TabletUsesRemaining)
    } else {
        None
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn pseudo_candidate(
    stat_id: &str,
    text: String,
    value: f64,
    preselected: bool,
    exact_value: bool,
) -> PseudoModCandidate {
    PseudoModCandidate {
        stat_id: stat_id.to_owned(),
        text,
        value,
        preselected,
        affix_slot: None,
        exact_value,
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn mark_covered(covered: &mut [bool], indices: &[usize]) {
    for &idx in indices {
        if let Some(slot) = covered.get_mut(idx) {
            *slot = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
