//! Waystone / Endgame Map dangerous modifier classifier.

use crate::model::{ItemCategory, ParsedItem};

/// Severity level for a hazardous Waystone modifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WaystoneDanger {
    Medium,
    High,
}

/// Warning metadata attached to a single hazardous Waystone modifier row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaystoneWarning {
    pub mod_index: usize,
    pub severity: WaystoneDanger,
    pub short_tag: &'static str,
}

/// Analyses a parsed Waystone item and returns warnings for hazardous modifiers.
#[must_use]
pub fn analyze_waystone_dangers(item: &ParsedItem) -> Vec<WaystoneWarning> {
    if item.category != Some(ItemCategory::Waystone) && item.waystone.tier.is_none() {
        return Vec::new();
    }
    let mut warnings = Vec::new();
    for (idx, m) in item.modifiers.iter().enumerate() {
        if let Some((severity, short_tag)) = classify_waystone_mod(&m.text.to_ascii_lowercase()) {
            warnings.push(WaystoneWarning {
                mod_index: idx,
                severity,
                short_tag,
            });
        }
    }
    warnings
}

fn classify_waystone_mod(lower: &str) -> Option<(WaystoneDanger, &'static str)> {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        classify_waystone_mod_blood(lower)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        classify_waystone_mod_rust(lower)
    }
}

#[cfg(all(target_os = "linux", feature = "blood-engine"))]
fn classify_waystone_mod_blood(lower: &str) -> Option<(WaystoneDanger, &'static str)> {
    unsafe extern "C" {
        fn bargain_blood_waystone_classify(text_ptr: *const u8, text_len: usize) -> i32;
    }
    const HIGH_TAGS: &[&str; 9] = &[
        "Reflect",
        "Reflect",
        "No Regen",
        "Less Recov",
        "-Max Res",
        "-Max Res",
        "Temp Chains",
        "Pen",
        "Pen",
    ];
    const MEDIUM_TAGS: &[&str; 19] = &[
        "Ele Weak",
        "Enfeeble",
        "Vuln",
        "Despair",
        "Ground",
        "Ground",
        "Ground",
        "Ground",
        "Extra Dmg",
        "Extra Dmg",
        "Extra Dmg",
        "Extra Dmg",
        "Crit",
        "Crit",
        "Flasks",
        "-Armour",
        "-ES",
        "-Evasion",
        "Curse",
    ];
    let bytes = lower.as_bytes();
    // SAFETY: `bytes` is a valid immutable slice for the duration of this synchronous C call,
    // and `bargain_blood_waystone_classify` only reads `text_len` bytes without retaining the pointer.
    let code = unsafe { bargain_blood_waystone_classify(bytes.as_ptr(), bytes.len()) };
    if (1..=9).contains(&code) {
        let idx = usize::try_from(code - 1).ok()?;
        return Some((WaystoneDanger::High, *HIGH_TAGS.get(idx)?));
    }
    if (101..=119).contains(&code) {
        let idx = usize::try_from(code - 101).ok()?;
        return Some((WaystoneDanger::Medium, *MEDIUM_TAGS.get(idx)?));
    }
    None
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn classify_waystone_mod_rust(lower: &str) -> Option<(WaystoneDanger, &'static str)> {
    const HIGH: &[(&str, &str)] = &[
        ("reflects ", "Reflect"),
        ("reflect ", "Reflect"),
        ("cannot regenerate", "No Regen"),
        ("less recovery rate", "Less Recov"),
        ("maximum player resistances", "-Max Res"),
        ("maximum resistances", "-Max Res"),
        ("temporal chains", "Temp Chains"),
        ("monsters penetrate", "Pen"),
        ("penetrate ", "Pen"),
    ];
    const MEDIUM: &[(&str, &str)] = &[
        ("elemental weakness", "Ele Weak"),
        ("enfeeble", "Enfeeble"),
        ("vulnerability", "Vuln"),
        ("despair", "Despair"),
        ("burning ground", "Ground"),
        ("chilled ground", "Ground"),
        ("shocked ground", "Ground"),
        ("desecrated ground", "Ground"),
        ("as extra fire damage", "Extra Dmg"),
        ("as extra cold damage", "Extra Dmg"),
        ("as extra lightning damage", "Extra Dmg"),
        ("as extra chaos damage", "Extra Dmg"),
        ("critical hit chance", "Crit"),
        ("critical damage bonus", "Crit"),
        ("reduced flask charges", "Flasks"),
        ("reduced armour", "-Armour"),
        ("reduced energy shield", "-ES"),
        ("reduced evasion", "-Evasion"),
        ("cursed with", "Curse"),
    ];

    for &(needle, tag) in HIGH {
        if lower.contains(needle) {
            return Some((WaystoneDanger::High, tag));
        }
    }
    for &(needle, tag) in MEDIUM {
        if lower.contains(needle) {
            return Some((WaystoneDanger::Medium, tag));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModifierOrigin, ParsedModifier, Rarity};

    fn wmod(text: &str) -> ParsedModifier {
        ParsedModifier {
            origin: ModifierOrigin::Explicit,
            affix_slot: None,
            text: text.to_owned(),
            template: text.to_owned(),
            values: Vec::new(),
            tier: None,
            name: None,
            stat_id: None,
            alt_stat_ids: Vec::new(),
            stat_text: None,
            unscalable: false,
        }
    }

    #[test]
    fn classifies_high_and_medium_waystone_dangers() {
        let item = ParsedItem {
            category: Some(ItemCategory::Waystone),
            rarity: Some(Rarity::Rare),
            modifiers: vec![
                wmod("Monsters penetrate 15% Elemental Resistances"),
                wmod("Players have 60% less Recovery Rate of Life and Energy Shield"),
                wmod("Players are Cursed with Temporal Chains"),
                wmod("Area has patches of Chilled Ground"),
                wmod("24% increased Pack Size in Map"),
            ],
            ..ParsedItem::default()
        };
        let warnings = analyze_waystone_dangers(&item);
        assert_eq!(warnings.len(), 4);
        assert_eq!(warnings[0].mod_index, 0);
        assert_eq!(warnings[0].severity, WaystoneDanger::High);
        assert_eq!(warnings[0].short_tag, "Pen");
        assert_eq!(warnings[1].short_tag, "Less Recov");
        assert_eq!(warnings[2].short_tag, "Temp Chains");
        assert_eq!(warnings[3].severity, WaystoneDanger::Medium);
        assert_eq!(warnings[3].short_tag, "Ground");
    }

    #[test]
    fn ignores_non_waystone_items() {
        let ring = ParsedItem {
            category: Some(ItemCategory::Ring),
            rarity: Some(Rarity::Rare),
            modifiers: vec![wmod("Monsters deal 10% of Damage as Extra Fire Damage")],
            ..ParsedItem::default()
        };
        assert_eq!(analyze_waystone_dangers(&ring), []);
    }
}
