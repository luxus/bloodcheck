//! Stat template matcher backed by GGG `trade2/data/stats` JSON.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use serde::Deserialize;

use crate::model::{ModValue, ModifierOrigin, ParseError};

const EMBEDDED_STATS_JSON: &str = include_str!("../data/trade2_stats.json");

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

const PLACEHOLDER_MAP_0: &[&[usize]] = &[&[]];
const PLACEHOLDER_MAP_1: &[&[usize]] = &[&[], &[0]];
const PLACEHOLDER_MAP_2: &[&[usize]] = &[&[], &[0], &[1], &[0, 1]];
const PLACEHOLDER_MAP_3: &[&[usize]] =
    &[&[], &[0], &[1], &[2], &[0, 1], &[0, 2], &[1, 2], &[0, 1, 2]];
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
#[derive(Clone, Debug, PartialEq)]
pub struct StatMatch {
    pub id: String,
    pub text: String,
    pub template: String,
    pub values: Vec<ModValue>,
    pub unscalable: bool,
}

#[derive(Deserialize)]
struct RawStatsResponse {
    result: Vec<RawStatGroup>,
}

#[derive(Deserialize)]
struct RawStatGroup {
    id: String,
    entries: Vec<RawStatEntry>,
}

#[derive(Deserialize)]
struct RawStatEntry {
    id: String,
    text: String,
    #[serde(default)]
    r#type: String,
}

/// Lookup index mapping normalised `#`-placeholder templates to `trade2` stat IDs.
#[derive(Clone, Debug, Default)]
pub struct StatDatabase {
    by_template: HashMap<String, Vec<StatEntry>>,
    by_singular: HashMap<String, Vec<StatEntry>>,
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
    /// Parses official GGG `/api/trade2/data/stats` JSON into a lookup index.
    ///
    /// # Errors
    /// Returns [`ParseError::InvalidStatsJson`] if JSON deserialisation fails.
    pub fn from_trade2_json(json: &str) -> Result<Self, ParseError> {
        let raw: RawStatsResponse = serde_json::from_str(json)
            .map_err(|err| ParseError::InvalidStatsJson(err.to_string()))?;

        let mut by_template: HashMap<String, Vec<StatEntry>> = HashMap::new();
        let mut by_singular: HashMap<String, Vec<StatEntry>> = HashMap::new();
        for group in raw.result {
            for entry in group.entries {
                let kind = if group.id.is_empty() {
                    entry.r#type
                } else {
                    group.id.clone()
                };
                let key = normalize_template(&entry.text);
                let singular_key = singularize_template(&key);
                let stat_entry = StatEntry {
                    id: entry.id,
                    text: entry.text,
                    kind,
                };
                by_template.entry(key).or_default().push(stat_entry.clone());
                by_singular
                    .entry(singular_key)
                    .or_default()
                    .push(stat_entry);
            }
        }

        Ok(Self {
            by_template,
            by_singular,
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
        self.by_template.len()
    }

    /// Matches a modifier line against the database, preferring `origin`'s bucket.
    #[must_use]
    pub fn match_mod_text(&self, raw_line: &str, origin: ModifierOrigin) -> Option<StatMatch> {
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

        for keep_literal in maps {
            let candidate = render_candidate(&template, &captured, keep_literal);
            let key = normalize_template(&candidate);
            if let Some(m) = pick_stat_match(
                &self.by_template,
                &key,
                preferred_kind,
                &captured,
                keep_literal,
                unscalable,
            ) {
                return Some(m);
            }
        }

        for keep_literal in maps {
            let candidate = render_candidate(&template, &captured, keep_literal);
            let key = singularize_template(&normalize_template(&candidate));
            if let Some(m) = pick_stat_match(
                &self.by_singular,
                &key,
                preferred_kind,
                &captured,
                keep_literal,
                unscalable,
            ) {
                return Some(m);
            }
        }

        None
    }
}

fn pick_stat_match(
    index: &HashMap<String, Vec<StatEntry>>,
    key: &str,
    preferred_kind: &str,
    captured: &[CapturedNumber],
    keep_literal: &[usize],
    unscalable: bool,
) -> Option<StatMatch> {
    let entries = index.get(key)?;
    let chosen = entries
        .iter()
        .find(|e| e.kind == preferred_kind)
        .or_else(|| entries.iter().find(|e| e.kind == "explicit"))
        .or_else(|| entries.first())?;
    let values = captured
        .iter()
        .enumerate()
        .filter(|(idx, _)| !keep_literal.contains(idx))
        .map(|(_, c)| c.mod_value)
        .collect();
    Some(StatMatch {
        id: chosen.id.clone(),
        text: chosen.text.clone(),
        template: chosen.text.clone(),
        values,
        unscalable,
    })
}

/// Extracts numeric rolls and returns a `#`-placeholder template for unrecognised mods too.
#[must_use]
pub fn extract_mod_template(raw_line: &str) -> (String, Vec<ModValue>, bool) {
    let (cleaned, unscalable) = strip_mod_suffixes(raw_line);
    let (template, captured) = extract_numbers_and_template(&cleaned);
    let values = captured.into_iter().map(|c| c.mod_value).collect();
    (template, values, unscalable)
}

/// Computes a conservative minimum filter roll for `trade2` search queries.
#[must_use]
pub fn suggest_min_value(value: f64, tolerance: f64) -> f64 {
    let clamped = tolerance.clamp(0.0, 1.0);
    if value >= 0.0 {
        (value * clamped).floor()
    } else {
        (value / clamped.max(0.01)).floor()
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
    let mut suggested = suggest_min_value(value, tolerance);
    if let Some(lo) = min_bound {
        suggested = suggested.max(lo);
    }
    if let Some(hi) = max_bound {
        suggested = suggested.min(hi);
    }
    suggested
}

#[derive(Clone, Debug)]
struct CapturedNumber {
    raw: String,
    mod_value: ModValue,
}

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

fn singularize_template(normalized: &str) -> String {
    normalized
        .split_whitespace()
        .map(|tok| {
            let trimmed = tok.trim_end_matches([',', '.', ';', ':']);
            let suffix = &tok[trimmed.len()..];
            let stem = trimmed.strip_suffix('s');
            if let Some(s) = stem
                && trimmed.len() >= 4
                && !trimmed.ends_with("ss")
                && !trimmed.ends_with("us")
                && !trimmed.ends_with("is")
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                if suffix.is_empty() {
                    s.to_owned()
                } else {
                    format!("{s}{suffix}")
                }
            } else {
                tok.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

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
}
