//! Stat template matcher backed by GGG `trade2/data/stats` JSON.

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use serde::{Deserialize, Serialize};

use crate::model::{ItemCategory, ModValue, ModifierOrigin, ParseError};

const EMBEDDED_STATS_JSON: &str = include_str!("../data/trade2_stats.json");
const EMBEDDED_STAT_ALIASES_JSON: &str = include_str!("../data/stat_aliases.json");

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const SUFFIX_MARKERS: &[&str] = &[
    " (unscalable)",
    " — Unscalable Value",
    " - Unscalable Value",
    " (augmented)",
    " (implicit)",
    " (rune)",
    " (enchant)",
    " (fractured)",
    " (desecrated)",
    " (crafted)",
    " (scourge)",
    " (added rune)",
];

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const PLACEHOLDER_MAP_0: &[&[usize]] = &[&[]];
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const PLACEHOLDER_MAP_1: &[&[usize]] = &[&[], &[0]];
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const PLACEHOLDER_MAP_2: &[&[usize]] = &[&[], &[0], &[1], &[0, 1]];
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const PLACEHOLDER_MAP_3: &[&[usize]] =
    &[&[], &[0], &[1], &[2], &[0, 1], &[0, 2], &[1, 2], &[0, 1, 2]];
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const PLACEHOLDER_MAP_4: &[&[usize]] = &[
    &[],
    &[0],
    &[1],
    &[2],
    &[3],
    &[0, 1],
    &[0, 2],
    &[0, 3],
    &[1, 2],
    &[1, 3],
    &[2, 3],
    &[0, 1, 2],
    &[0, 1, 3],
    &[0, 2, 3],
    &[1, 2, 3],
    &[0, 1, 2, 3],
];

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

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Deserialize)]
struct RawStatsResponse {
    result: Vec<RawStatGroup>,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Deserialize)]
struct RawStatGroup {
    id: String,
    entries: Vec<RawStatEntry>,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Deserialize)]
struct RawStatEntry {
    id: String,
    text: String,
    #[serde(default)]
    r#type: String,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatQualifier {
    None,
    Local,
    Global,
    Charm,
    Flask,
    Jewel,
    Weapons,
    Armour,
    Jewellery,
    Other,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Deserialize)]
struct RawStatAlias {
    m: String,
    s: Vec<String>,
    #[serde(default)]
    v: Option<f64>,
    #[serde(default)]
    n: bool,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Clone, Debug)]
struct IndexedStatEntry {
    entry: StatEntry,
    qualifier: StatQualifier,
    fixed_value: Option<f64>,
    negate: bool,
    is_alias: bool,
}

/// Lookup index mapping normalised `#`-placeholder templates to `trade2` stat IDs.
#[derive(Clone, Debug, Default)]
pub struct StatDatabase {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    blood: Option<Arc<crate::blood_bridge::BloodStatsHandle>>,
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    by_template: HashMap<String, Vec<IndexedStatEntry>>,
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    by_singular: HashMap<String, Vec<IndexedStatEntry>>,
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
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    pub(crate) fn blood_handle(&self) -> Option<&crate::blood_bridge::BloodStatsHandle> {
        self.blood.as_deref()
    }

    /// Parses official GGG `/api/trade2/data/stats` JSON into a lookup index.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidStatsJson`] if JSON deserialisation fails.
    pub fn from_trade2_json(json: &str) -> Result<Self, ParseError> {
        #[cfg(all(target_os = "linux", feature = "blood-engine"))]
        {
            let handle = crate::blood_bridge::open_stats_db(json, EMBEDDED_STAT_ALIASES_JSON)?;
            Ok(Self {
                blood: Some(Arc::new(handle)),
            })
        }
        #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
        {
            let raw: RawStatsResponse = serde_json::from_str(json)
                .map_err(|err| ParseError::InvalidStatsJson(err.to_string()))?;

            let mut by_template: HashMap<String, Vec<IndexedStatEntry>> = HashMap::new();
            let mut by_singular: HashMap<String, Vec<IndexedStatEntry>> = HashMap::new();
            let mut by_suffix: HashMap<String, Vec<IndexedStatEntry>> = HashMap::new();
            for group in raw.result {
                let group_is_pseudo = group.id == "pseudo";
                for entry in group.entries {
                    let kind = if group.id.is_empty() {
                        entry.r#type
                    } else {
                        group.id.clone()
                    };
                    let (stripped_base, qualifier) = extract_stat_qualifier(&entry.text);
                    let key = normalize_template(&entry.text);
                    let singular_key = singularize_template(&key);
                    let extra_keys = (qualifier != StatQualifier::None).then(|| {
                        let base_key = normalize_template(stripped_base);
                        let base_singular = singularize_template(&base_key);
                        (base_key, base_singular)
                    });
                    let suffix = entry.id.split_once('.').map(|(_, rest)| rest.to_owned());
                    let stat_entry = StatEntry {
                        id: entry.id,
                        text: entry.text,
                        kind,
                    };
                    let indexed = IndexedStatEntry {
                        entry: stat_entry,
                        qualifier,
                        fixed_value: None,
                        negate: false,
                        is_alias: false,
                    };
                    if !group_is_pseudo && let Some(suf) = suffix {
                        by_suffix.entry(suf).or_default().push(indexed.clone());
                    }
                    by_template.entry(key).or_default().push(indexed.clone());
                    by_singular
                        .entry(singular_key)
                        .or_default()
                        .push(indexed.clone());

                    if let Some((base_key, base_singular)) = extra_keys {
                        by_template
                            .entry(base_key)
                            .or_default()
                            .push(indexed.clone());
                        by_singular.entry(base_singular).or_default().push(indexed);
                    }
                }
            }

            index_stat_aliases(&mut by_template, &mut by_singular, &by_suffix);

            Ok(Self {
                by_template,
                by_singular,
            })
        }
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
        #[cfg(all(target_os = "linux", feature = "blood-engine"))]
        {
            self.blood
                .as_deref()
                .map_or(0, crate::blood_bridge::BloodStatsHandle::template_count)
        }
        #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
        {
            self.by_template.len()
        }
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
        #[cfg(all(target_os = "linux", feature = "blood-engine"))]
        {
            crate::blood_bridge::match_mod(self.blood.as_deref()?, raw_line, origin, category)
        }
        #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
        {
            const ANTONYMS: &[(&str, &str)] = &[
                ("reduced", "increased"),
                ("increased", "reduced"),
                ("less", "more"),
                ("more", "less"),
            ];
            let (cleaned, unscalable) = strip_mod_suffixes(raw_line);
            let (template, captured) = extract_numbers_and_template(&cleaned);
            let preferred_kind = origin.stat_bucket();

            let maps = match captured.len() {
                0 => PLACEHOLDER_MAP_0,
                1 => PLACEHOLDER_MAP_1,
                2 => PLACEHOLDER_MAP_2,
                3 => PLACEHOLDER_MAP_3,
                4 => PLACEHOLDER_MAP_4,
                _ => return None,
            };

            if let Some(m) = self.lookup_template_passes(
                &template,
                &captured,
                maps,
                preferred_kind,
                category,
                unscalable,
            ) {
                return Some(m);
            }

            for &(from, to) in ANTONYMS {
                if let Some(swapped) = replace_whole_word_ci(&template, from, to)
                    && let Some(mut m) = self.lookup_template_passes(
                        &swapped,
                        &captured,
                        maps,
                        preferred_kind,
                        category,
                        unscalable,
                    )
                {
                    for v in &mut m.values {
                        v.value = -v.value;
                        let (old_min, old_max) = (v.min, v.max);
                        v.min = old_max.map(|x| -x);
                        v.max = old_min.map(|x| -x);
                    }
                    return Some(m);
                }
            }

            if captured.is_empty() {
                let chance_tpl = format!("#% chance to {template}");
                if let Some(mut m) = self.lookup_template_passes(
                    &chance_tpl,
                    &[],
                    PLACEHOLDER_MAP_0,
                    preferred_kind,
                    category,
                    unscalable,
                ) {
                    if m.values.is_empty() {
                        m.values.push(ModValue {
                            value: 100.0,
                            min: Some(100.0),
                            max: Some(100.0),
                            is_decimal: false,
                        });
                    }
                    return Some(m);
                }
            }

            None
        }
    }

    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    fn lookup_template_passes(
        &self,
        template: &str,
        captured: &[CapturedNumber],
        maps: &[&[usize]],
        preferred_kind: &str,
        category: Option<ItemCategory>,
        unscalable: bool,
    ) -> Option<StatMatch> {
        for keep_literal in maps {
            let candidate = render_candidate(template, captured, keep_literal);
            let key = normalize_template(&candidate);
            if let Some(m) = pick_stat_match(
                &self.by_template,
                &key,
                preferred_kind,
                category,
                captured,
                keep_literal,
                unscalable,
            ) {
                return Some(m);
            }
        }

        for keep_literal in maps {
            let candidate = render_candidate(template, captured, keep_literal);
            let key = singularize_template(&normalize_template(&candidate));
            if let Some(m) = pick_stat_match(
                &self.by_singular,
                &key,
                preferred_kind,
                category,
                captured,
                keep_literal,
                unscalable,
            ) {
                return Some(m);
            }
        }

        None
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn index_stat_aliases(
    by_template: &mut HashMap<String, Vec<IndexedStatEntry>>,
    by_singular: &mut HashMap<String, Vec<IndexedStatEntry>>,
    by_suffix: &HashMap<String, Vec<IndexedStatEntry>>,
) {
    let Ok(aliases) = serde_json::from_str::<Vec<RawStatAlias>>(EMBEDDED_STAT_ALIASES_JSON) else {
        return;
    };
    for alias in aliases {
        let alias_key = normalize_template(&alias.m);
        if alias_key.is_empty() {
            continue;
        }
        let alias_singular = singularize_template(&alias_key);
        for suffix in &alias.s {
            let Some(targets) = by_suffix.get(suffix) else {
                continue;
            };
            for target in targets {
                let mut cloned = target.clone();
                cloned.fixed_value = alias.v;
                cloned.negate = alias.n;
                cloned.is_alias = true;
                by_template
                    .entry(alias_key.clone())
                    .or_default()
                    .push(cloned.clone());
                by_singular
                    .entry(alias_singular.clone())
                    .or_default()
                    .push(cloned);
            }
        }
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn pick_stat_match(
    index: &HashMap<String, Vec<IndexedStatEntry>>,
    key: &str,
    preferred_kind: &str,
    category: Option<ItemCategory>,
    captured: &[CapturedNumber],
    keep_literal: &[usize],
    unscalable: bool,
) -> Option<StatMatch> {
    let entries = index.get(key)?;
    let ranked: Vec<_> = entries
        .iter()
        .map(|e| {
            let kind_rank = if e.entry.kind == preferred_kind {
                2u8
            } else {
                u8::from(e.entry.kind == "explicit")
            };
            let direct_rank = u8::from(!e.is_alias);
            let ctx_rank = stat_id_context_rank(&e.entry.id, preferred_kind, category);
            let qual_rank = qualifier_rank(e.qualifier, category, key);
            ((kind_rank, direct_rank, ctx_rank, qual_rank), e)
        })
        .collect();
    let best_rank = ranked.iter().map(|(r, _)| *r).max()?;
    let chosen = ranked.iter().find(|(r, _)| *r == best_rank)?.1;
    let mut alt_ids = Vec::new();
    for &(r, e) in &ranked {
        if r == best_rank && e.entry.id != chosen.entry.id && !alt_ids.contains(&e.entry.id) {
            alt_ids.push(e.entry.id.clone());
        }
    }
    let mut values: Vec<ModValue> = captured
        .iter()
        .enumerate()
        .filter(|(idx, _)| !keep_literal.contains(idx))
        .map(|(_, c)| c.mod_value)
        .collect();
    if chosen.negate {
        for v in &mut values {
            v.value = -v.value;
            let (old_min, old_max) = (v.min, v.max);
            v.min = old_max.map(|x| -x);
            v.max = old_min.map(|x| -x);
        }
    }
    if values.is_empty()
        && let Some(fixed) = chosen.fixed_value
    {
        values.push(ModValue {
            value: fixed,
            min: Some(fixed),
            max: Some(fixed),
            is_decimal: (fixed - fixed.round()).abs() > 1e-6,
        });
    }
    Some(StatMatch {
        id: chosen.entry.id.clone(),
        alt_ids,
        text: chosen.entry.text.clone(),
        template: chosen.entry.text.clone(),
        values,
        unscalable,
    })
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn stat_id_context_rank(stat_id: &str, preferred_kind: &str, category: Option<ItemCategory>) -> u8 {
    let prefer = |cond: bool| if cond { 2 } else { 0 };
    let suffix = stat_id.split_once('.').map_or(stat_id, |(_, rest)| rest);
    let is_weapon = category.is_some_and(ItemCategory::is_weapon);
    let is_shield = matches!(
        category,
        Some(
            ItemCategory::TowerShield
                | ItemCategory::Targe
                | ItemCategory::CrestShield
                | ItemCategory::Buckler
        )
    );
    let is_body_armour_rune =
        preferred_kind == "rune" && category == Some(ItemCategory::BodyArmour);

    if suffix.starts_with("stat_3831171903|") {
        return prefer(category == Some(ItemCategory::Jewel));
    }

    match suffix {
        // `# to Spirit` — rune-on-body-armour vs equipment.
        "stat_2704225257" => prefer(is_body_armour_rune),
        "stat_3981240776" => prefer(!is_body_armour_rune),
        // `#% increased Spirit` — Sceptre local vs global.
        "stat_3984865854" => prefer(category == Some(ItemCategory::Sceptre)),
        "stat_1416406066" => prefer(category != Some(ItemCategory::Sceptre)),
        // Weapon local vs global (`all Attributes`, `Critical Hit Chance`, `Dazes on Hit`).
        "stat_2897413282" | "stat_2375316951" | "stat_2933846633" => prefer(is_weapon),
        "stat_1379411836" | "stat_587431675" | "stat_3146310524" => prefer(!is_weapon),
        // Focus / Staff / Wand specific `#% more Spell (Fire) Damage`.
        "stat_3217704906" => prefer(category == Some(ItemCategory::Focus)),
        "stat_2886964002" | "stat_2819922232" => prefer(category == Some(ItemCategory::Staff)),
        "stat_586295982" | "stat_1727490735" => prefer(category == Some(ItemCategory::Wand)),
        // `Has # Charm Slot` — Belt local additional vs total.
        "stat_2582079000" => {
            if category == Some(ItemCategory::Belt) {
                2
            } else {
                1
            }
        }
        "stat_1416292992" => u8::from(category != Some(ItemCategory::Belt)),
        // `Recover #% of maximum Mana on Kill` — Shield vs global.
        "stat_1030153674" => prefer(is_shield),
        "stat_1604736568" => prefer(!is_shield),
        _ => 1,
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn extract_stat_qualifier(text: &str) -> (&str, StatQualifier) {
    const QUALIFIERS: &[(&str, StatQualifier)] = &[
        (" (Local)", StatQualifier::Local),
        (" (Global)", StatQualifier::Global),
        (" (Charm)", StatQualifier::Charm),
        (" (Flask)", StatQualifier::Flask),
        (" (Jewel)", StatQualifier::Jewel),
        (" (Weapons)", StatQualifier::Weapons),
        (" (Armour)", StatQualifier::Armour),
        (" (Jewellery)", StatQualifier::Jewellery),
        (" (Gold Piles)", StatQualifier::Other),
        (" (Tablets)", StatQualifier::Other),
    ];
    let trimmed = text.trim();
    for &(suffix, qualifier) in QUALIFIERS {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            return (prefix.trim_end(), qualifier);
        }
    }
    (trimmed, StatQualifier::None)
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn qualifier_rank(
    qualifier: StatQualifier,
    category: Option<ItemCategory>,
    normalized_key: &str,
) -> u8 {
    match qualifier {
        StatQualifier::Local => {
            let matches_armour = category.is_some_and(ItemCategory::is_armour_or_shield)
                && is_local_armour_stat(normalized_key);
            let matches_weapon = category.is_some_and(ItemCategory::is_weapon)
                && is_local_weapon_stat(normalized_key);
            if matches_armour || matches_weapon {
                3
            } else {
                0
            }
        }
        StatQualifier::Global => {
            if category.is_some_and(|c| c.is_armour_or_shield() || c.is_weapon()) {
                1
            } else {
                2
            }
        }
        StatQualifier::Charm => u8::from(category == Some(ItemCategory::Charm)) * 3,
        StatQualifier::Flask => u8::from(category == Some(ItemCategory::Flask)) * 3,
        StatQualifier::Jewel => u8::from(category == Some(ItemCategory::Jewel)) * 3,
        StatQualifier::Weapons => u8::from(category.is_some_and(ItemCategory::is_weapon)) * 3,
        StatQualifier::Armour => {
            u8::from(category.is_some_and(ItemCategory::is_armour_or_shield)) * 3
        }
        StatQualifier::Jewellery => u8::from(category.is_some_and(ItemCategory::is_jewellery)) * 3,
        StatQualifier::None => 1,
        StatQualifier::Other => 0,
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_local_armour_stat(key: &str) -> bool {
    key.contains("armour")
        || key.contains("evasion rating")
        || key.contains("maximum energy shield")
        || key.contains("block chance")
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_local_weapon_stat(key: &str) -> bool {
    key.contains("attack speed")
        || key.contains("accuracy rating")
        || key.contains("culling strike")
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn replace_whole_word_ci(input: &str, from: &str, to: &str) -> Option<String> {
    let mut changed = false;
    let mut out = String::with_capacity(input.len() + 8);
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
            if ch.is_ascii_alphabetic() {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = input.get(start..i).unwrap_or_default();
                if word.eq_ignore_ascii_case(from) {
                    out.push_str(to);
                    changed = true;
                } else {
                    out.push_str(word);
                }
            } else {
                out.push(ch);
                i += ch.len_utf8();
            }
        } else {
            break;
        }
    }
    changed.then_some(out)
}

/// Extracts numeric rolls and returns a `#`-placeholder template for unrecognised mods too.
#[must_use]
pub fn extract_mod_template(raw_line: &str) -> (String, Vec<ModValue>, bool) {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::extract_template(raw_line)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let (cleaned, unscalable) = strip_mod_suffixes(raw_line);
        let (template, captured) = extract_numbers_and_template(&cleaned);
        let values = captured.into_iter().map(|c| c.mod_value).collect();
        (template, values, unscalable)
    }
}

/// Computes a conservative minimum filter roll for `trade2` search queries.
#[must_use]
pub fn suggest_min_value(value: f64, tolerance: f64) -> f64 {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::suggest_min_value(false, value, tolerance, None, None)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let clamped = tolerance.clamp(0.0, 1.0);
        if value >= 0.0 {
            (value * clamped).floor()
        } else {
            (value / clamped.max(0.01)).floor()
        }
    }
}

/// Computes a conservative minimum roll clamped to an optional `(min, max)` roll range.
#[must_use]
pub fn suggest_min_value_bounded(
    value: f64,
    tolerance: f64,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
) -> f64 {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::suggest_min_value(false, value, tolerance, min_bound, max_bound)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let mut suggested = suggest_min_value(value, tolerance);
        if let Some(lo) = min_bound {
            suggested = suggested.max(lo);
        }
        if let Some(hi) = max_bound {
            suggested = suggested.min(hi);
        }
        suggested
    }
}

/// Computes a Unique minimum roll relative to the `(min, max)` roll span (exact on perfect rolls).
#[must_use]
pub fn suggest_unique_min_value(
    value: f64,
    tolerance: f64,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
) -> f64 {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::suggest_min_value(true, value, tolerance, min_bound, max_bound)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        if let (Some(lo), Some(hi)) = (min_bound, max_bound)
            && (hi - lo).abs() > 1e-6
        {
            if value >= hi - 1e-6 {
                return value;
            }
            let frac = 1.0 - tolerance.clamp(0.5, 1.0);
            let raw = (value - (hi - lo) * frac).max(lo);
            let whole = (value - value.round()).abs() < 1e-6
                && (lo - lo.round()).abs() < 1e-6
                && (hi - hi.round()).abs() < 1e-6;
            return if whole {
                raw.floor()
            } else {
                (raw * 10.0).floor() / 10.0
            };
        }
        suggest_min_value_bounded(value, tolerance, min_bound, max_bound)
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
#[derive(Clone, Debug)]
struct CapturedNumber {
    raw: String,
    mod_value: ModValue,
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn strip_mod_suffixes(input: &str) -> (String, bool) {
    let mut s = input.trim().to_owned();
    let mut unscalable = false;
    loop {
        let mut stripped = false;
        for marker in SUFFIX_MARKERS {
            if let Some(prefix) = s.strip_suffix(marker) {
                if matches!(
                    *marker,
                    " (unscalable)" | " — Unscalable Value" | " - Unscalable Value"
                ) {
                    unscalable = true;
                }
                s = prefix.trim_end().to_owned();
                stripped = true;
                break;
            }
        }
        if !stripped {
            if let Some(prefix) = strip_trailing_max_level(&s) {
                s = prefix.trim_end().to_owned();
                continue;
            }
            break;
        }
    }
    (s, unscalable)
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn strip_trailing_max_level(input: &str) -> Option<&str> {
    let trimmed = input.trim_end();
    let without_close = trimmed.strip_suffix(')')?;
    let open = without_close.rfind(" (")?;
    let inner = without_close.get(open + 2..)?;
    let lower = inner.to_ascii_lowercase();
    let rest = lower.strip_prefix("max level ")?;
    if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
        trimmed.get(..open)
    } else {
        None
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn normalize_template(text: &str) -> String {
    let trimmed = text.trim();
    let stripped = trimmed
        .strip_prefix('+')
        .or_else(|| trimmed.strip_prefix('-'))
        .unwrap_or(trimmed);
    stripped
        .replace("+#", "#")
        .replace("-#", "#")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

#[cfg(any(test, not(all(target_os = "linux", feature = "blood-engine"))))]
fn singularize_template(normalized: &str) -> String {
    normalized
        .split_whitespace()
        .map(|tok| {
            let trimmed = tok.trim_end_matches([',', '.', ';', ':']);
            let suffix = &tok[trimmed.len()..];
            let is_word = trimmed
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-');
            if !is_word {
                return tok.to_owned();
            }
            let base = if trimmed.len() >= 5
                && let Some(stem) = trimmed.strip_suffix("ies")
            {
                format!("{stem}y")
            } else if trimmed.len() >= 5
                && (trimmed.ends_with("ches")
                    || trimmed.ends_with("shes")
                    || trimmed.ends_with("xes")
                    || trimmed.ends_with("zes"))
            {
                trimmed[..trimmed.len() - 2].to_owned()
            } else if trimmed.len() >= 4
                && let Some(stem) = trimmed.strip_suffix('s')
                && !trimmed.ends_with("ss")
                && !trimmed.ends_with("us")
                && !trimmed.ends_with("is")
                && !trimmed.ends_with("os")
            {
                stem.to_owned()
            } else {
                return tok.to_owned();
            };
            if suffix.is_empty() {
                base
            } else {
                format!("{base}{suffix}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn render_candidate(template: &str, captured: &[CapturedNumber], keep_literal: &[usize]) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut idx = 0usize;
    for ch in template.chars() {
        if ch == '#' {
            if keep_literal.contains(&idx)
                && let Some(item) = captured.get(idx)
            {
                out.push_str(&item.raw);
            } else {
                out.push('#');
            }
            idx += 1;
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn extract_numbers_and_template(input: &str) -> (String, Vec<CapturedNumber>) {
    let cleaned = input.replace("()", "").replace("(...)", "");
    let bytes = cleaned.as_bytes();
    let mut out = String::with_capacity(cleaned.len());
    let mut captured = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        let is_signed_start = (b == b'+' || b == b'-')
            && i + 1 < bytes.len()
            && bytes[i + 1].is_ascii_digit()
            && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());

        if b.is_ascii_digit() || is_signed_start {
            let num_start = i;
            if is_signed_start {
                i += 1;
            }
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let mut is_decimal = false;
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                is_decimal = true;
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let raw_slice = cleaned.get(num_start..i).unwrap_or_default();
            let value = raw_slice.parse::<f64>().unwrap_or(0.0);

            let (min, max, next_i) = parse_optional_range(&cleaned, i);
            i = next_i;
            if min.is_some_and(|v| v.fract() != 0.0) || max.is_some_and(|v| v.fract() != 0.0) {
                is_decimal = true;
            }

            captured.push(CapturedNumber {
                raw: raw_slice.to_owned(),
                mod_value: ModValue {
                    value,
                    min,
                    max,
                    is_decimal,
                },
            });
            out.push('#');
        } else if let Some(ch) = cleaned.get(i..).and_then(|s| s.chars().next()) {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    (out, captured)
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_optional_range(text: &str, start: usize) -> (Option<f64>, Option<f64>, usize) {
    let Some(rest) = text.get(start..) else {
        return (None, None, start);
    };
    let Some(after_open) = rest.strip_prefix('(') else {
        return (None, None, start);
    };
    let Some(close_rel) = after_open.find(')') else {
        return (None, None, start);
    };
    let Some(inner) = after_open.get(..close_rel) else {
        return (None, None, start);
    };
    let end = start + 1 + close_rel + 1;

    if let Some((lo_s, hi_s)) = inner.split_once('-')
        && let (Ok(lo), Ok(hi)) = (lo_s.trim().parse::<f64>(), hi_s.trim().parse::<f64>())
    {
        return (Some(lo), Some(hi), end);
    }
    if let Ok(single) = inner.trim().parse::<f64>() {
        return (Some(single), Some(single), end);
    }
    (None, None, start)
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
    fn singularizes_ies_es_and_s_without_corrupting_words() {
        assert_eq!(singularize_template("enemies in area"), "enemy in area");
        assert_eq!(singularize_template("allies gain"), "ally gain");
        assert_eq!(singularize_template("breaches open"), "breach open");
        assert_eq!(singularize_template("hexes apply"), "hex apply");
        assert_eq!(
            singularize_template("has # charm slots"),
            "has # charm slot"
        );
        assert_eq!(
            singularize_template("glass status radius chaos"),
            "glass status radius chaos"
        );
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
