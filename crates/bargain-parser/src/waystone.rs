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
