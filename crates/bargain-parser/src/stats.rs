//! Stat template matcher backed by Blood `bargain_core` and GGG `trade2/data/stats` JSON.

use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::model::{ItemCategory, ModValue, ModifierOrigin, ParseError};

const EMBEDDED_STATS_JSON: &str = include_str!("../data/trade2_stats.json");
const EMBEDDED_STAT_ALIASES_JSON: &str = include_str!("../data/stat_aliases.json");

/// A single entry loaded from `/api/trade2/data/stats`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatEntry {
    pub id: String,
    pub text: String,
    pub kind: String,
}

/// Successful match of a modifier line against a [`StatDatabase`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatMatch {
    pub id: String,
    pub alt_ids: Vec<String>,
    pub text: String,
    pub template: String,
    pub values: Vec<ModValue>,
    pub unscalable: bool,
}

/// Lookup index mapping normalised `#`-placeholder templates to `trade2` stat IDs.
#[derive(Clone, Debug, Default)]
pub struct StatDatabase {
    blood: Option<Arc<crate::blood_bridge::BloodStatsHandle>>,
}

static RUNTIME_STATS: RwLock<Option<Arc<StatDatabase>>> = RwLock::new(None);

/// Parses and installs a runtime `trade2/data/stats` override used by [`parse_item_default`].
///
/// Guards against corrupt/truncated payloads by requiring at least 500 unique templates.
///
/// # Errors
/// Returns [`ParseError::InvalidStatsJson`] if JSON is invalid or unexpectedly small.
pub fn install_runtime_stats_json(json: &str) -> Result<usize, ParseError> {
    let db = StatDatabase::from_trade2_json(json)?;
    let count = db.template_count();
    if count < 500 {
        return Err(ParseError::InvalidStatsJson(format!(
            "stats DB too small ({count} templates)"
        )));
    }
    if let Ok(mut guard) = RUNTIME_STATS.write() {
        *guard = Some(Arc::new(db));
    }
    Ok(count)
}

/// Returns the currently installed runtime stat DB, or `None` if only embedded is loaded.
#[must_use]
pub fn runtime_stats() -> Option<Arc<StatDatabase>> {
    RUNTIME_STATS.read().ok().and_then(|g| g.clone())
}

impl StatDatabase {
    pub(crate) fn blood_handle(&self) -> Option<&crate::blood_bridge::BloodStatsHandle> {
        self.blood.as_deref()
    }

    /// Parses official GGG `/api/trade2/data/stats` JSON into a lookup index.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidStatsJson`] if JSON deserialisation fails.
    pub fn from_trade2_json(json: &str) -> Result<Self, ParseError> {
        let handle = crate::blood_bridge::open_stats_db(json, EMBEDDED_STAT_ALIASES_JSON)?;
        Ok(Self {
            blood: Some(Arc::new(handle)),
        })
    }

    /// Returns the embedded curated `trade2` stat database compiled into the crate.
    #[must_use]
    pub fn embedded() -> &'static Self {
        static DB: OnceLock<StatDatabase> = OnceLock::new();
        DB.get_or_init(|| Self::from_trade2_json(EMBEDDED_STATS_JSON).unwrap_or_default())
    }

    /// Number of unique normalised stat templates indexed.
    #[must_use]
    pub fn template_count(&self) -> usize {
        self.blood
            .as_deref()
            .map_or(0, crate::blood_bridge::BloodStatsHandle::template_count)
    }

    /// Matches a modifier line against the database, preferring `origin`'s bucket.
    #[must_use]
    pub fn match_mod_text(&self, raw_line: &str, origin: ModifierOrigin) -> Option<StatMatch> {
        self.match_mod_text_with_context(raw_line, origin, None)
    }

    /// Matches a modifier line (or joined multiline block) using item category for
    /// `(Local)`/`(Global)` and slot-scoped qualifier disambiguation.
    #[must_use]
    pub fn match_mod_text_with_context(
        &self,
        raw_line: &str,
        origin: ModifierOrigin,
        category: Option<ItemCategory>,
    ) -> Option<StatMatch> {
        crate::blood_bridge::match_mod(self.blood.as_deref()?, raw_line, origin, category)
    }
}

/// Extracts numeric rolls and returns a `#`-placeholder template for unrecognised mods too.
#[must_use]
pub fn extract_mod_template(raw_line: &str) -> (String, Vec<ModValue>, bool) {
    crate::blood_bridge::extract_template(raw_line)
}

/// Computes a conservative minimum filter roll for `trade2` search queries.
#[must_use]
pub fn suggest_min_value(value: f64, tolerance: f64) -> f64 {
    crate::blood_bridge::suggest_min_value(false, value, tolerance, None, None)
}

/// Computes a conservative minimum roll clamped to an optional `(min, max)` roll range.
#[must_use]
pub fn suggest_min_value_bounded(
    value: f64,
    tolerance: f64,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
) -> f64 {
    crate::blood_bridge::suggest_min_value(false, value, tolerance, min_bound, max_bound)
}

/// Computes a Unique minimum roll relative to the `(min, max)` roll span (exact on perfect rolls).
#[must_use]
pub fn suggest_unique_min_value(
    value: f64,
    tolerance: f64,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
) -> f64 {
    crate::blood_bridge::suggest_min_value(true, value, tolerance, min_bound, max_bound)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_stats_db_loads_and_matches_core_mods() {
        let db = StatDatabase::embedded();
        assert!(db.template_count() >= 50);

        let life = db
            .match_mod_text("+87(80-89) to maximum Life", ModifierOrigin::Explicit)
            .unwrap();
        assert_eq!(life.id, "explicit.stat_3299347043");
        assert_eq!(life.values.len(), 1);
        assert!((life.values[0].value - 87.0).abs() < f64::EPSILON);
        assert_eq!(life.values[0].min, Some(80.0));
        assert_eq!(life.values[0].max, Some(89.0));

        let imp_res = db
            .match_mod_text(
                "+18% to Fire Resistance (implicit)",
                ModifierOrigin::Implicit,
            )
            .unwrap();
        assert_eq!(imp_res.id, "implicit.stat_3372524247");

        let flat_phys = db
            .match_mod_text(
                "Adds 14 to 29 Physical Damage to Attacks",
                ModifierOrigin::Explicit,
            )
            .unwrap();
        assert_eq!(flat_phys.id, "explicit.stat_3032590688");
        assert_eq!(flat_phys.values.len(), 2);
    }

    #[test]
    fn suggest_min_value_applies_floor_tolerance() {
        assert!((suggest_min_value(87.0, 0.9) - 78.0).abs() < f64::EPSILON);
        assert!((suggest_min_value(100.0, 1.0) - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn disambiguates_local_global_and_slot_qualifiers() {
        let db = StatDatabase::embedded();
        let boots_ar = db
            .match_mod_text_with_context(
                "+59(50-70) to Armour",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Boots),
            )
            .unwrap();
        assert_eq!(boots_ar.id, "explicit.stat_3484657501");

        let ring_ar = db
            .match_mod_text_with_context(
                "+50 to Armour",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Ring),
            )
            .unwrap();
        assert_eq!(ring_ar.id, "explicit.stat_809229260");

        let xbow_as = db
            .match_mod_text_with_context(
                "+15% increased Attack Speed",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Crossbow),
            )
            .unwrap();
        assert_eq!(xbow_as.id, "explicit.stat_210067635");

        let charm_dur = db
            .match_mod_text_with_context(
                "20% increased Duration",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Charm),
            )
            .unwrap();
        assert_eq!(charm_dur.id, "explicit.stat_2541588185");

        let flask_dur = db
            .match_mod_text_with_context(
                "20% increased Duration",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Flask),
            )
            .unwrap();
        assert_eq!(flask_dur.id, "explicit.stat_1256719186");
    }

    #[test]
    fn matches_antonym_reduced_increased_with_negated_values() {
        let db = StatDatabase::embedded();
        let m = db
            .match_mod_text_with_context(
                "10(8-12)% reduced Movement Speed",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Boots),
            )
            .unwrap();
        assert_eq!(m.text, "#% increased Movement Speed");
        assert!((m.values[0].value - -10.0).abs() < f64::EPSILON);
        assert_eq!(m.values[0].min, Some(-12.0));
        assert_eq!(m.values[0].max, Some(-8.0));
    }

    #[test]
    fn matches_generic_100_percent_chance_fallback_and_negated_aliases() {
        let synthetic_json = r##"{
            "result": [{
                "id": "implicit",
                "entries": [{
                    "id": "implicit.stat_999999999",
                    "text": "#% chance to Confuse Frogs on Hit",
                    "type": "implicit"
                }]
            }]
        }"##;
        let db = StatDatabase::from_trade2_json(synthetic_json).unwrap();
        let m = db
            .match_mod_text("Confuse Frogs on Hit", ModifierOrigin::Implicit)
            .unwrap();
        assert_eq!(m.id, "implicit.stat_999999999");
        assert_eq!(m.values.len(), 1);
        assert!((m.values[0].value - 100.0).abs() < f64::EPSILON);
        assert_eq!(m.values[0].min, Some(100.0));
        assert_eq!(m.values[0].max, Some(100.0));

        let embedded = StatDatabase::embedded();
        let fewer = embedded
            .match_mod_text("You can apply one fewer Curse", ModifierOrigin::Implicit)
            .unwrap();
        assert_eq!(fewer.id, "implicit.stat_30642521");
        assert!((fewer.values[0].value - -1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn disambiguates_duplicate_text_poe2_stat_ids_by_context() {
        let db = StatDatabase::embedded();
        let cases = [
            (
                "+53(51-53) to Spirit",
                ModifierOrigin::Explicit,
                ItemCategory::BodyArmour,
                "explicit.stat_3981240776",
            ),
            (
                "+20 to Spirit",
                ModifierOrigin::Rune,
                ItemCategory::BodyArmour,
                "rune.stat_2704225257",
            ),
            (
                "+42 to Spirit",
                ModifierOrigin::Explicit,
                ItemCategory::Amulet,
                "explicit.stat_3981240776",
            ),
            (
                "30% increased Critical Hit Chance",
                ModifierOrigin::Explicit,
                ItemCategory::Bow,
                "explicit.stat_2375316951",
            ),
            (
                "30% increased Critical Hit Chance",
                ModifierOrigin::Explicit,
                ItemCategory::Ring,
                "explicit.stat_587431675",
            ),
            (
                "+15 to all Attributes",
                ModifierOrigin::Explicit,
                ItemCategory::Ring,
                "explicit.stat_1379411836",
            ),
            (
                "+15 to all Attributes",
                ModifierOrigin::Explicit,
                ItemCategory::Bow,
                "explicit.stat_2897413282",
            ),
            (
                "40% increased Spirit",
                ModifierOrigin::Explicit,
                ItemCategory::Sceptre,
                "explicit.stat_3984865854",
            ),
            (
                "40% increased Spirit",
                ModifierOrigin::Explicit,
                ItemCategory::Amulet,
                "explicit.stat_1416406066",
            ),
            (
                "35% more Spell Damage",
                ModifierOrigin::Explicit,
                ItemCategory::Focus,
                "explicit.stat_3217704906",
            ),
            (
                "35% more Spell Damage",
                ModifierOrigin::Explicit,
                ItemCategory::Staff,
                "explicit.stat_2886964002",
            ),
            (
                "35% more Spell Damage",
                ModifierOrigin::Explicit,
                ItemCategory::Wand,
                "explicit.stat_586295982",
            ),
        ];
        for (text, origin, cat, expected) in cases {
            let m = db
                .match_mod_text_with_context(text, origin, Some(cat))
                .unwrap();
            assert_eq!(m.id, expected, "{text} on {cat:?} ({origin:?})");
            assert!(
                m.alt_ids.is_empty(),
                "expected unique stat ID for {text} on {cat:?}, got alt_ids={:?}",
                m.alt_ids
            );
        }
    }

    #[test]
    fn suggest_unique_min_value_uses_roll_span_and_keeps_perfect_exact() {
        assert!((suggest_unique_min_value(60.0, 0.9, Some(40.0), Some(60.0)) - 60.0).abs() < 1e-6);
        // Span = 20, 10% delta = 2 -> 58 - 2 = 56 (instead of floor(58 * 0.9) = 52).
        assert!((suggest_unique_min_value(58.0, 0.9, Some(40.0), Some(60.0)) - 56.0).abs() < 1e-6);
        // Decimal range: span = 5, 10% delta = 0.5 -> 8.8 - 0.5 = 8.3.
        assert!((suggest_unique_min_value(8.8, 0.9, Some(7.0), Some(12.0)) - 8.3).abs() < 1e-6);
        // Clamped to lower bound.
        assert!((suggest_unique_min_value(40.0, 0.9, Some(40.0), Some(60.0)) - 40.0).abs() < 1e-6);
    }

    #[test]
    fn preserves_tied_alt_ids_for_unresolved_duplicates() {
        let db = StatDatabase::embedded();
        let tied_blind = db
            .match_mod_text_with_context(
                "Enemies in your Presence are Blinded",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Helmet),
            )
            .unwrap();
        assert_eq!(tied_blind.alt_ids.len(), 1);
        assert_ne!(tied_blind.id, tied_blind.alt_ids[0]);

        let tied_fog = db
            .match_mod_text_with_context(
                "Delirium Fog in Map lasts 5 additional seconds before dissipating",
                ModifierOrigin::Explicit,
                Some(ItemCategory::Waystone),
            )
            .unwrap();
        assert_eq!(tied_fog.alt_ids.len(), 1);
        assert_ne!(tied_fog.id, tied_fog.alt_ids[0]);

        let synthetic_tie = r##"{
            "result": [{
                "id": "explicit",
                "entries": [
                    { "id": "explicit.stat_111", "text": "# to Frogs", "type": "explicit" },
                    { "id": "explicit.stat_222", "text": "# to Frogs", "type": "explicit" }
                ]
            }]
        }"##;
        let tie_db = StatDatabase::from_trade2_json(synthetic_tie).unwrap();
        let m = tie_db
            .match_mod_text("+5 to Frogs", ModifierOrigin::Explicit)
            .unwrap();
        assert_eq!(m.id, "explicit.stat_111");
        assert_eq!(m.alt_ids, vec!["explicit.stat_222".to_owned()]);
    }
}
