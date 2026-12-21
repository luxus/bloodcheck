//! Typed Path of Exile 2 item, modifier, and error models.

use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Failures produced when parsing clipboard item text or stat databases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// Clipboard text contained no non-whitespace content.
    EmptyInput,
    /// First section lacked a valid `Item Class:` / `Rarity:` header.
    MissingHeader,
    /// Embedded or supplied `trade2/data/stats` JSON failed to parse.
    InvalidStatsJson(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "clipboard item text is empty"),
            Self::MissingHeader => write!(f, "missing PoE 2 item header (Item Class / Rarity)"),
            Self::InvalidStatsJson(detail) => write!(f, "invalid trade2 stats JSON: {detail}"),
        }
    }
}

impl Error for ParseError {}

/// Item rarity classification parsed from the clipboard header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
    Currency,
    Gem,
    DivinationCard,
    Quest,
    Unknown,
}

impl Rarity {
    /// Maps a clipboard `Rarity:` value to a typed [`Rarity`].
    #[must_use]
    pub fn from_label(label: &str) -> Self {
        match label.trim().to_ascii_lowercase().as_str() {
            "normal" => Self::Normal,
            "magic" => Self::Magic,
            "rare" => Self::Rare,
            "unique" => Self::Unique,
            "currency" => Self::Currency,
            "gem" => Self::Gem,
            "divination card" => Self::DivinationCard,
            "quest" => Self::Quest,
            _ => Self::Unknown,
        }
    }
}

/// Typed PoE 2 item category derived from the clipboard `Item Class:` line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemCategory {
    BodyArmour,
    Helmet,
    Gloves,
    Boots,
    TowerShield,
    Targe,
    CrestShield,
    Buckler,
    Focus,
    Quiver,
    Bow,
    Crossbow,
    OneHandedMace,
    TwoHandedMace,
    Quarterstaff,
    Spear,
    Flail,
    OneHandedSword,
    TwoHandedSword,
    OneHandedAxe,
    TwoHandedAxe,
    Claw,
    Dagger,
    Wand,
    Staff,
    Sceptre,
    Talisman,
    Amulet,
    Ring,
    Belt,
    Jewel,
    Flask,
    Charm,
    Waystone,
    Tablet,
    MapFragment,
    SkillGem,
    SupportGem,
    MetaGem,
    Currency,
    Rune,
    SoulCore,
    Unknown,
}

impl ItemCategory {
    /// Returns `true` for armour, shields, and foci (where defence/block mods are local).
    #[must_use]
    pub const fn is_armour_or_shield(self) -> bool {
        matches!(
            self,
            Self::BodyArmour
                | Self::Helmet
                | Self::Gloves
                | Self::Boots
                | Self::TowerShield
                | Self::Targe
                | Self::CrestShield
                | Self::Buckler
                | Self::Focus
        )
    }

    /// Returns `true` for weapons (where attack speed, accuracy, and culling strike are local).
    #[must_use]
    pub const fn is_weapon(self) -> bool {
        matches!(
            self,
            Self::Bow
                | Self::Crossbow
                | Self::OneHandedMace
                | Self::TwoHandedMace
                | Self::Quarterstaff
                | Self::Spear
                | Self::Flail
                | Self::OneHandedSword
                | Self::TwoHandedSword
                | Self::OneHandedAxe
                | Self::TwoHandedAxe
                | Self::Claw
                | Self::Dagger
                | Self::Wand
                | Self::Staff
                | Self::Sceptre
                | Self::Talisman
        )
    }

    /// Returns `true` for jewellery slots (where defence mods are global).
    #[must_use]
    pub const fn is_jewellery(self) -> bool {
        matches!(self, Self::Amulet | Self::Ring | Self::Belt)
    }

    /// Maps a clipboard `Item Class:` string into a typed [`ItemCategory`].
    #[must_use]
    pub fn from_item_class(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "body armours" | "body armour" => Self::BodyArmour,
            "helmets" | "helmet" => Self::Helmet,
            "gloves" => Self::Gloves,
            "boots" => Self::Boots,
            "shields" | "tower shields" => Self::TowerShield,
            "targes" => Self::Targe,
            "crest shields" => Self::CrestShield,
            "bucklers" | "buckler" => Self::Buckler,
            "foci" | "focus" => Self::Focus,
            "quivers" | "quiver" => Self::Quiver,
            "bows" | "bow" => Self::Bow,
            "crossbows" | "crossbow" => Self::Crossbow,
            "one hand maces" => Self::OneHandedMace,
            "two hand maces" => Self::TwoHandedMace,
            "quarterstaves" | "quarterstaff" | "warstaves" => Self::Quarterstaff,
            "spears" | "spear" => Self::Spear,
            "flails" | "flail" => Self::Flail,
            "one hand swords" => Self::OneHandedSword,
            "two hand swords" => Self::TwoHandedSword,
            "one hand axes" => Self::OneHandedAxe,
            "two hand axes" => Self::TwoHandedAxe,
            "claws" | "claw" => Self::Claw,
            "daggers" | "dagger" => Self::Dagger,
            "wands" | "wand" => Self::Wand,
            "staves" | "staff" => Self::Staff,
            "sceptres" | "sceptre" => Self::Sceptre,
            "talismans" | "talisman" => Self::Talisman,
            "amulets" | "amulet" => Self::Amulet,
            "rings" | "ring" => Self::Ring,
            "belts" | "belt" => Self::Belt,
            "jewels" | "jewel" => Self::Jewel,
            "life flasks" | "mana flasks" | "hybrid flasks" | "flasks" => Self::Flask,
            "charms" | "charm" => Self::Charm,
            "waystones" | "waystone" => Self::Waystone,
            "tablets" | "tablet" => Self::Tablet,
            "map fragments" => Self::MapFragment,
            "skill gems" => Self::SkillGem,
            "support gems" => Self::SupportGem,
            "meta gems" => Self::MetaGem,
            "stackable currency" | "currency" => Self::Currency,
            "socketable" | "runes" | "augment" => Self::Rune,
            "soul cores" => Self::SoulCore,
            _ => Self::Unknown,
        }
    }

    /// Returns the GGG `trade2` filter category ID for this item class, if mapped.
    #[must_use]
    pub const fn trade_category_id(self) -> Option<&'static str> {
        match self {
            Self::BodyArmour => Some("armour.chest"),
            Self::Helmet => Some("armour.helmet"),
            Self::Gloves => Some("armour.gloves"),
            Self::Boots => Some("armour.boots"),
            Self::TowerShield => Some("armour.towershield"),
            Self::Targe => Some("armour.targe"),
            Self::CrestShield => Some("armour.crestshield"),
            Self::Buckler => Some("armour.buckler"),
            Self::Focus => Some("armour.focus"),
            Self::Quiver => Some("armour.quiver"),
            Self::Bow => Some("weapon.bow"),
            Self::Crossbow => Some("weapon.crossbow"),
            Self::OneHandedMace => Some("weapon.onemace"),
            Self::TwoHandedMace => Some("weapon.twomace"),
            Self::Quarterstaff => Some("weapon.warstaff"),
            Self::Spear => Some("weapon.spear"),
            Self::Flail => Some("weapon.flail"),
            Self::OneHandedSword => Some("weapon.onesword"),
            Self::TwoHandedSword => Some("weapon.twosword"),
            Self::OneHandedAxe => Some("weapon.oneaxe"),
            Self::TwoHandedAxe => Some("weapon.twoaxe"),
            Self::Claw => Some("weapon.claw"),
            Self::Dagger => Some("weapon.dagger"),
            Self::Wand => Some("weapon.wand"),
            Self::Staff => Some("weapon.staff"),
            Self::Sceptre => Some("weapon.sceptre"),
            Self::Talisman => Some("weapon.talisman"),
            Self::Amulet => Some("accessory.amulet"),
            Self::Ring => Some("accessory.ring"),
            Self::Belt => Some("accessory.belt"),
            Self::Jewel => Some("jewel"),
            Self::Flask => Some("flask"),
            Self::Charm => Some("flask.charm"),
            Self::Waystone => Some("map.waystone"),
            Self::Tablet => Some("map.tablet"),
            Self::MapFragment => Some("map.fragment"),
            Self::SkillGem => Some("gem.activegem"),
            Self::SupportGem => Some("gem.supportgem"),
            Self::MetaGem => Some("gem.metagem"),
            Self::Currency | Self::Rune | Self::SoulCore | Self::Unknown => None,
        }
    }
}

/// Explicit affix slot reported by PoE 2's advanced modifier header (`{ Prefix ... }` / `{ Suffix ... }`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AffixSlot {
    Prefix,
    Suffix,
}

/// Origin/bucket of a parsed modifier line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModifierOrigin {
    Implicit,
    Explicit,
    Prefix,
    Suffix,
    Enchant,
    Rune,
    Fractured,
    Desecrated,
    Crafted,
    Mutated,
    Corrupted,
    Pseudo,
}

impl ModifierOrigin {
    /// Preferred `trade2/data/stats` bucket name for this origin.
    #[must_use]
    pub const fn stat_bucket(self) -> &'static str {
        match self {
            Self::Implicit => "implicit",
            Self::Enchant | Self::Corrupted => "enchant",
            Self::Rune => "rune",
            Self::Fractured => "fractured",
            Self::Desecrated => "desecrated",
            Self::Pseudo => "pseudo",
            Self::Explicit | Self::Prefix | Self::Suffix | Self::Crafted | Self::Mutated => {
                "explicit"
            }
        }
    }
}

/// Single numeric roll extracted from a modifier line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModValue {
    pub value: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub is_decimal: bool,
}

/// A parsed modifier with optional resolved `trade2` stat ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParsedModifier {
    pub origin: ModifierOrigin,
    #[serde(default)]
    pub affix_slot: Option<AffixSlot>,
    pub text: String,
    pub template: String,
    pub values: Vec<ModValue>,
    pub tier: Option<u32>,
    pub name: Option<String>,
    pub stat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_stat_ids: Vec<String>,
    pub stat_text: Option<String>,
    pub unscalable: bool,
}

impl ParsedModifier {
    /// Returns `true` when any captured roll includes a real `(min-max)` range.
    #[must_use]
    pub fn has_variable_roll(&self) -> bool {
        self.values.iter().any(
            |v| matches!((v.min, v.max), (Some(lo), Some(hi)) if (hi - lo).abs() > f64::EPSILON),
        )
    }

    /// Returns `true` when the modifier has numeric value(s) without a variable `(min-max)` range.
    #[must_use]
    pub fn is_fixed_roll(&self) -> bool {
        !self.values.is_empty() && !self.has_variable_roll()
    }
}

/// Weapon offence properties parsed from a weapon clipboard section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeaponStats {
    pub physical_damage: Option<(f64, f64)>,
    pub elemental_damage: Vec<(f64, f64)>,
    pub chaos_damage: Option<(f64, f64)>,
    pub crit_chance: Option<f64>,
    pub attacks_per_second: Option<f64>,
    pub reload_time: Option<f64>,
}

impl WeaponStats {
    /// Physical damage per second when both damage range and APS are present.
    #[must_use]
    pub fn physical_dps(&self) -> Option<f64> {
        let ((lo, hi), aps) = (self.physical_damage?, self.attacks_per_second?);
        Some(f64::midpoint(lo, hi) * aps)
    }

    /// Combined elemental damage per second when elemental rolls and APS are present.
    #[must_use]
    pub fn elemental_dps(&self) -> Option<f64> {
        let aps = self.attacks_per_second?;
        if self.elemental_damage.is_empty() {
            return None;
        }
        let avg_sum: f64 = self
            .elemental_damage
            .iter()
            .map(|(lo, hi)| f64::midpoint(*lo, *hi))
            .sum();
        Some(avg_sum * aps)
    }

    /// Chaos damage per second when chaos damage range and APS are present.
    #[must_use]
    pub fn chaos_dps(&self) -> Option<f64> {
        let ((lo, hi), aps) = (self.chaos_damage?, self.attacks_per_second?);
        Some(f64::midpoint(lo, hi) * aps)
    }

    /// Total weapon DPS across physical, elemental, and chaos components.
    #[must_use]
    pub fn total_dps(&self) -> Option<f64> {
        let aps = self.attacks_per_second?;
        let mut total = 0.0;
        let mut any = false;
        if let Some((lo, hi)) = self.physical_damage {
            total += f64::midpoint(lo, hi);
            any = true;
        }
        for (lo, hi) in &self.elemental_damage {
            total += f64::midpoint(*lo, *hi);
            any = true;
        }
        if let Some((lo, hi)) = self.chaos_damage {
            total += f64::midpoint(lo, hi);
            any = true;
        }
        if any { Some(total * aps) } else { None }
    }

    /// Physical DPS normalized to 20% quality when the weapon is modifiable.
    #[must_use]
    pub fn physical_dps_q20(&self, quality: Option<u32>, modifiable: bool) -> Option<f64> {
        let pdps = self.physical_dps()?;
        Some(scale_to_quality_20(pdps, quality, modifiable))
    }

    /// Total DPS with only the physical portion scaled to 20% quality (PoE 2 multiplicative rule).
    #[must_use]
    pub fn total_dps_q20(&self, quality: Option<u32>, modifiable: bool) -> Option<f64> {
        let _ = self.attacks_per_second?;
        let mut total = 0.0;
        let mut any = false;
        if let Some(pdps) = self.physical_dps_q20(quality, modifiable) {
            total += pdps;
            any = true;
        }
        if let Some(edps) = self.elemental_dps() {
            total += edps;
            any = true;
        }
        if let Some(cdps) = self.chaos_dps() {
            total += cdps;
            any = true;
        }
        if any { Some(total) } else { None }
    }
}

/// Scales a PoE 2 physical/defence property multiplicatively up to 20% quality.
#[must_use]
pub fn scale_to_quality_20(val: f64, current_quality: Option<u32>, modifiable: bool) -> f64 {
    if !modifiable {
        return val;
    }
    let q = current_quality.unwrap_or(0);
    if q >= 20 {
        return val;
    }
    val * 1.20 / (1.0 + f64::from(q) / 100.0)
}

fn scale_u32_q20(val: Option<u32>, quality: Option<u32>, modifiable: bool) -> Option<u32> {
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled defence values are non-negative integers fitting well within u32"
    )]
    val.map(|v| {
        scale_to_quality_20(f64::from(v), quality, modifiable)
            .max(0.0)
            .round() as u32
    })
}

/// Defence properties parsed from armour, shield, focus, or spirit items.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArmourStats {
    pub armour: Option<u32>,
    pub evasion: Option<u32>,
    pub energy_shield: Option<u32>,
    pub block_chance: Option<f64>,
    pub spirit: Option<u32>,
}

impl ArmourStats {
    /// Armour normalized to 20% quality when modifiable.
    #[must_use]
    pub fn armour_q20(&self, quality: Option<u32>, modifiable: bool) -> Option<u32> {
        scale_u32_q20(self.armour, quality, modifiable)
    }

    /// Evasion rating normalized to 20% quality when modifiable.
    #[must_use]
    pub fn evasion_q20(&self, quality: Option<u32>, modifiable: bool) -> Option<u32> {
        scale_u32_q20(self.evasion, quality, modifiable)
    }

    /// Energy shield normalized to 20% quality when modifiable.
    #[must_use]
    pub fn energy_shield_q20(&self, quality: Option<u32>, modifiable: bool) -> Option<u32> {
        scale_u32_q20(self.energy_shield, quality, modifiable)
    }
}

/// Endgame Waystone properties.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaystoneStats {
    pub tier: Option<u32>,
    pub monster_level: Option<u32>,
    pub revives: Option<u32>,
    pub pack_size: Option<u32>,
    pub magic_monsters: Option<u32>,
    pub rare_monsters: Option<u32>,
    pub item_rarity: Option<u32>,
    pub item_quantity: Option<u32>,
    pub waystone_drop_chance: Option<u32>,
}

/// Level and attribute requirements.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirements {
    pub level: Option<u32>,
    pub strength: Option<u32>,
    pub dexterity: Option<u32>,
    pub intelligence: Option<u32>,
}

/// Skill / support / meta gem properties.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GemStats {
    pub level: Option<u32>,
    pub spirit_cost: Option<u32>,
}

/// Stack size for stackable currency and fragments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackSize {
    pub current: u32,
    pub max: u32,
}

/// Item state flags.
#[allow(
    clippy::struct_excessive_bools,
    reason = "these seven flags are independent orthogonal PoE 2 item attributes"
)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemFlags {
    pub corrupted: bool,
    pub mirrored: bool,
    pub sanctified: bool,
    pub unidentified: bool,
    pub fractured: bool,
    pub desecrated: bool,
    pub foil: bool,
}

/// Complete typed representation of a parsed PoE 2 clipboard item.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParsedItem {
    pub item_class: String,
    pub category: Option<ItemCategory>,
    pub rarity: Option<Rarity>,
    pub name: Option<String>,
    pub base_type: Option<String>,
    pub quality: Option<u32>,
    pub item_level: Option<u32>,
    pub area_level: Option<u32>,
    pub augment_sockets: Option<u32>,
    pub price_note: Option<String>,
    pub requirements: Requirements,
    pub weapon: WeaponStats,
    pub armour: ArmourStats,
    pub waystone: WaystoneStats,
    pub gem: GemStats,
    pub stack_size: Option<StackSize>,
    pub flags: ItemFlags,
    #[serde(default)]
    pub has_advanced_mods: bool,
    #[serde(default)]
    pub prefix_count: Option<u32>,
    #[serde(default)]
    pub suffix_count: Option<u32>,
    pub modifiers: Vec<ParsedModifier>,
    /// Lines that the parser did not classify or resolve to a stat ID.
    pub unparsed: Vec<String>,
    /// Raw sections separated by `--------`.
    pub sections: Vec<String>,
}

impl ParsedItem {
    /// Returns `true` when currency/quality can still modify this item.
    #[must_use]
    pub const fn is_modifiable(&self) -> bool {
        !self.flags.corrupted && !self.flags.mirrored && !self.flags.sanctified
    }

    /// Returns `(max_prefixes, max_suffixes)` for rarities with deterministic affix caps.
    #[must_use]
    pub const fn max_affix_slots(&self) -> Option<(u32, u32)> {
        match self.rarity {
            Some(Rarity::Magic) => Some((1, 1)),
            Some(Rarity::Rare) => {
                if matches!(self.category, Some(ItemCategory::Jewel)) {
                    Some((2, 2))
                } else {
                    Some((3, 3))
                }
            }
            _ => None,
        }
    }

    /// Returns the number of open prefix slots when advanced modifier headers were parsed.
    #[must_use]
    pub fn empty_prefix_count(&self) -> Option<u32> {
        let (max_pre, _) = self.max_affix_slots()?;
        let used = self.prefix_count?;
        Some(max_pre.saturating_sub(used))
    }

    /// Returns the number of open suffix slots when advanced modifier headers were parsed.
    #[must_use]
    pub fn empty_suffix_count(&self) -> Option<u32> {
        let (_, max_suf) = self.max_affix_slots()?;
        let used = self.suffix_count?;
        Some(max_suf.saturating_sub(used))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_poe2_quality_to_20_multiplicatively() {
        assert!((scale_to_quality_20(100.0, None, true) - 120.0).abs() < 1e-6);
        assert!((scale_to_quality_20(110.0, Some(10), true) - 120.0).abs() < 1e-6);
        assert!((scale_to_quality_20(125.0, Some(25), true) - 125.0).abs() < 1e-6);
        assert!((scale_to_quality_20(100.0, None, false) - 100.0).abs() < 1e-6);

        let armour = ArmourStats {
            armour: Some(100),
            ..ArmourStats::default()
        };
        assert_eq!(armour.armour_q20(None, true), Some(120));
        assert_eq!(armour.armour_q20(None, false), Some(100));

        let weapon = WeaponStats {
            physical_damage: Some((100.0, 100.0)),
            elemental_damage: vec![(50.0, 50.0)],
            attacks_per_second: Some(1.0),
            ..WeaponStats::default()
        };
        // Only physical scales: 100 * 1.2 + 50 = 170.
        assert!((weapon.physical_dps_q20(None, true).unwrap() - 120.0).abs() < 1e-6);
        assert!((weapon.total_dps_q20(None, true).unwrap() - 170.0).abs() < 1e-6);
    }
}
