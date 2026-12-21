//! Typed GGG `trade2` request, response, league, and price-distribution models.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Top-level `POST /api/trade2/search/{league}` request payload.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TradeSearchRequest {
    pub query: TradeQuery,
    #[serde(default)]
    pub sort: HashMap<String, String>,
}

impl TradeSearchRequest {
    /// Creates a search request sorted by ascending listing price.
    #[must_use]
    pub fn by_price_asc(query: TradeQuery) -> Self {
        let mut sort = HashMap::new();
        sort.insert("price".to_owned(), "asc".to_owned());
        Self { query, sort }
    }
}

/// Core `query` block of a `trade2` search request.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TradeQuery {
    pub status: TradeStatusFilter,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    #[serde(default)]
    pub stats: Vec<TradeStatGroup>,
    #[serde(default)]
    pub filters: TradeFilters,
}

/// Online / buyout status filter.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TradeStatusFilter {
    pub option: String,
}

impl Default for TradeStatusFilter {
    fn default() -> Self {
        Self {
            option: "securable".to_owned(),
        }
    }
}

/// Group of stat filters (`and`, `count`, `if`, `not`).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeStatGroup {
    #[serde(rename = "type")]
    pub group_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<FilterRange>,
    #[serde(default)]
    pub filters: Vec<TradeStatFilter>,
    #[serde(default)]
    pub disabled: bool,
}

/// Single stat constraint referencing a `trade2/data/stats` ID.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeStatFilter {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<FilterRange>,
    #[serde(default)]
    pub disabled: bool,
}

/// Numeric min/max filter bound.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FilterRange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

/// String option wrapper used by GGG boolean/enum filters.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct FilterOption {
    pub option: String,
}

/// Filter groups supported by GGG `trade2`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TradeFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_filters: Option<FilterSection<TypeFilters>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub equipment_filters: Option<FilterSection<EquipmentFilters>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub req_filters: Option<FilterSection<ReqFilters>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_filters: Option<FilterSection<MapFilters>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub misc_filters: Option<FilterSection<MiscFilters>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trade_filters: Option<FilterSection<TradeQueryFilters>>,
}

/// Listing-level filters (`filters.trade_filters`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TradeQueryFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collapse: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed: Option<FilterOption>,
}

/// Wrapper for `{ "filters": T }`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FilterSection<T> {
    pub filters: T,
}

/// Item category, rarity, ilvl, and quality filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct TypeFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rarity: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ilvl: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<FilterRange>,
}

/// Weapon and armour numeric filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct EquipmentFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dps: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdps: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edps: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aps: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crit: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reload_time: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ar: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ev: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub es: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spirit: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rune_sockets: Option<FilterRange>,
}

/// Requirement filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct ReqFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lvl: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub str: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dex: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub int: Option<FilterRange>,
}

/// Waystone / map filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MapFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_tier: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_packsize: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_iir: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_revives: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_bonus: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_magic_monsters: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map_rare_monsters: Option<FilterRange>,
}

/// Miscellaneous item state filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MiscFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub twice_corrupted: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sanctified: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identified: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fractured_item: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<FilterRange>,
}

/// Response from `POST /api/trade2/search/{league}`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TradeSearchResponse {
    pub id: String,
    #[serde(default)]
    pub result: Vec<String>,
    #[serde(default)]
    pub total: usize,
}

/// Response from `GET /api/trade2/fetch/{ids}?query={id}`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeFetchResponse {
    #[serde(default)]
    pub result: Vec<Option<TradeFetchEntry>>,
}

/// Single fetched listing wrapper.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeFetchEntry {
    pub id: String,
    pub listing: TradeListingDetails,
}

/// Listing metadata returned inside a fetch entry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeListingDetails {
    pub indexed: Option<String>,
    pub account: ListingAccount,
    pub price: Option<ListingPrice>,
    #[serde(default)]
    pub hideout_token: Option<String>,
    #[serde(default)]
    pub fee: Option<u64>,
    #[serde(default)]
    pub method: Option<String>,
}

/// Seller account metadata.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ListingAccount {
    pub name: String,
    #[serde(rename = "lastCharacterName")]
    pub last_character_name: Option<String>,
}

/// Asking price attached to a listing.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ListingPrice {
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub amount: f64,
    pub currency: String,
}

/// Flattened listing summary ready for overlay display.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TradeListing {
    pub id: String,
    pub account_name: String,
    pub amount: f64,
    pub currency: String,
    pub indexed: Option<String>,
    pub listed_times: usize,
    #[serde(default)]
    pub hideout_token: Option<String>,
    #[serde(default)]
    pub has_buyout: bool,
}

/// Response from `GET /api/trade2/data/leagues`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeaguesResponse {
    #[serde(default)]
    pub result: Vec<LeagueInfo>,
}

/// Single PoE 2 league descriptor.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct LeagueInfo {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub realm: Option<String>,
}

/// Bulk exchange request payload for `POST /api/trade2/exchange/{league}`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExchangeRequest {
    pub query: ExchangeQuery,
    pub sort: HashMap<String, String>,
}

/// Bulk exchange query block.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExchangeQuery {
    pub status: TradeStatusFilter,
    pub have: Vec<String>,
    pub want: Vec<String>,
}

/// Response from `POST /api/trade2/exchange/{league}`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ExchangeResponse {
    pub id: String,
    #[serde(default)]
    pub total: usize,
}

/// Price distribution summary computed from grouped listings in the dominant currency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PriceDistribution {
    pub currency: String,
    pub count: usize,
    pub min: f64,
    pub p25: f64,
    pub median: f64,
    pub p75: f64,
    pub max: f64,
}

/// Combined outcome of a `search` + `fetch` price check.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PriceCheckResult {
    pub query_id: String,
    pub total: usize,
    pub browser_url: String,
    pub listings: Vec<TradeListing>,
    pub distribution: Option<PriceDistribution>,
    #[serde(default)]
    pub session_authenticated: bool,
}

/// Builds the browser fallback URL for a `trade2` search.
#[must_use]
pub fn trade2_browser_url(league: &str, query_id: Option<&str>) -> String {
    trade2_browser_url_with_query(league, query_id, None)
}

/// Builds the browser fallback URL for a `trade2` search, optionally appending a `?q=` query payload.
#[must_use]
pub fn trade2_browser_url_with_query(
    league: &str,
    query_id: Option<&str>,
    request: Option<&TradeSearchRequest>,
) -> String {
    const MAX_QUERY_JSON_BYTES: usize = 4096;
    let encoded_league = encode_path_segment(league);
    match query_id {
        Some(id) if !id.is_empty() => format!(
            "https://www.pathofexile.com/trade2/search/poe2/{encoded_league}/{}",
            encode_path_segment(id)
        ),
        _ => {
            let base = format!("https://www.pathofexile.com/trade2/search/poe2/{encoded_league}");
            if let Some(req) = request
                && let Ok(json) = serde_json::to_string(req)
                && json.len() <= MAX_QUERY_JSON_BYTES
            {
                return format!("{base}?q={}", encode_path_segment(&json));
            }
            base
        }
    }
}

/// Builds the `poe2wiki.net` lookup URL for an item name or base type.
#[must_use]
pub fn poe2wiki_url(name: &str) -> String {
    let normalized = name.trim().replace(' ', "_");
    format!(
        "https://www.poe2wiki.net/wiki/{}",
        encode_path_segment(&normalized)
    )
}

/// Builds the `poe2db.tw` search URL for an item name or base type.
#[must_use]
pub fn poe2db_url(name: &str) -> String {
    format!(
        "https://poe2db.tw/us/search?q={}",
        encode_path_segment(name.trim())
    )
}

/// Builds the Craft of Exile (PoE 2 beta) import URL for a raw clipboard item text.
#[must_use]
pub fn craft_of_exile_poe2_url(raw_item_text: &str) -> String {
    const BASE: &str = "https://beta.craftofexile.com/?game=poe2";
    const MAX_ENCODED_BYTES: usize = 6 * 1024;
    let trimmed = raw_item_text.trim();
    if trimmed.is_empty() {
        return BASE.to_owned();
    }
    let normalized = trimmed.replace("\r\n", "\n");
    let encoded = encode_path_segment(&normalized);
    if encoded.len() > MAX_ENCODED_BYTES {
        return BASE.to_owned();
    }
    format!("{BASE}&eimport={encoded}")
}

fn encode_path_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Deduplicates repeated identical listings by the same account.
#[must_use]
pub fn group_listings(entries: &[TradeFetchEntry]) -> Vec<TradeListing> {
    let mut out: Vec<TradeListing> = Vec::new();
    for entry in entries {
        let Some(price) = &entry.listing.price else {
            continue;
        };
        if let Some(existing) = out.iter_mut().find(|item| {
            item.account_name == entry.listing.account.name
                && item.currency == price.currency
                && (item.amount - price.amount).abs() < f64::EPSILON
        }) {
            existing.listed_times += 1;
            continue;
        }
        let has_buyout = entry.listing.hideout_token.is_some()
            || entry.listing.fee.is_some()
            || entry.listing.method.as_deref() == Some("securable");
        out.push(TradeListing {
            id: entry.id.clone(),
            account_name: entry.listing.account.name.clone(),
            amount: price.amount,
            currency: price.currency.clone(),
            indexed: entry.listing.indexed.clone(),
            listed_times: 1,
            hideout_token: entry.listing.hideout_token.clone(),
            has_buyout,
        });
    }
    out
}

/// Summarises listings using the most common asking currency.
#[must_use]
pub fn summarize_listings(listings: &[TradeListing]) -> Option<PriceDistribution> {
    summarize_listings_preferred(listings, None)
}

/// Summarises listings, preferring `preferred_currency` when it is meaningfully represented
/// (at least 2 listings or 30% of all listings); otherwise falls back to the dominant currency.
#[must_use]
pub fn summarize_listings_preferred(
    listings: &[TradeListing],
    preferred_currency: Option<&str>,
) -> Option<PriceDistribution> {
    if listings.is_empty() {
        return None;
    }

    let chosen = preferred_currency
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|pref| {
            let count = listings.iter().filter(|l| l.currency == pref).count();
            if count >= 2 || (count > 0 && count * 10 >= listings.len() * 3) {
                Some(pref)
            } else {
                None
            }
        });

    let dominant = if let Some(pref) = chosen {
        pref
    } else {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for listing in listings {
            *counts.entry(listing.currency.as_str()).or_default() += 1;
        }
        counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))?
            .0
    };

    let mut prices: Vec<f64> = listings
        .iter()
        .filter(|l| l.currency == dominant)
        .map(|l| l.amount)
        .collect();
    prices.sort_by(f64::total_cmp);
    if prices.is_empty() {
        return None;
    }

    Some(PriceDistribution {
        currency: dominant.to_owned(),
        count: prices.len(),
        min: prices[0],
        p25: percentile(&prices, 0.25),
        median: percentile(&prices, 0.50),
        p75: percentile(&prices, 0.75),
        max: prices[prices.len() - 1],
    })
}

/// Formats an ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`) as a compact relative age.
#[must_use]
pub fn format_relative_age(indexed: Option<&str>, now_unix_secs: u64) -> String {
    let Some(raw) = indexed.map(str::trim).filter(|s| !s.is_empty()) else {
        return "—".to_owned();
    };
    let Some(ts_secs) = parse_iso8601_utc_unix(raw) else {
        return raw
            .replace('T', " ")
            .trim_end_matches('Z')
            .chars()
            .take(16)
            .collect();
    };
    let diff = now_unix_secs.saturating_sub(ts_secs);
    if diff < 5 {
        "just now".to_owned()
    } else if diff < 60 {
        format!("{diff}s ago")
    } else if diff < 3_600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3_600)
    } else {
        format!("{}d ago", diff / 86_400)
    }
}

fn parse_iso8601_utc_unix(raw: &str) -> Option<u64> {
    if raw.len() < 19 {
        return None;
    }
    let bytes = raw.as_bytes();
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !matches!(bytes.get(10), Some(b'T' | b' '))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let year = raw.get(0..4)?.parse::<i64>().ok()?;
    let month = raw.get(5..7)?.parse::<u32>().ok()?;
    let day = raw.get(8..10)?.parse::<u32>().ok()?;
    let hour = raw.get(11..13)?.parse::<u64>().ok()?;
    let minute = raw.get(14..16)?.parse::<u64>().ok()?;
    let second = raw.get(17..19)?.parse::<u64>().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if days < 0 {
        return None;
    }
    let days_u64 = u64::try_from(days).ok()?;
    Some(days_u64 * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// Howard Hinnant's civil-from-days inverse: days since Unix epoch (`1970-01-01`).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let m = i64::from(month);
    let d = i64::from(day);
    let y = year - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "listing arrays hold at most ~100 prices"
    )]
    let idx = ((sorted.len() - 1) as f64 * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_wiki_and_poe2db_urls() {
        assert_eq!(
            poe2wiki_url("Artificer's Orb"),
            "https://www.poe2wiki.net/wiki/Artificer%27s_Orb"
        );
        assert_eq!(
            poe2db_url("Slipstrike Vest"),
            "https://poe2db.tw/us/search?q=Slipstrike%20Vest"
        );
    }

    #[test]
    fn serializes_count_group_value_and_omits_when_none() {
        let count_group = TradeStatGroup {
            group_type: "count".to_owned(),
            value: Some(FilterRange {
                min: Some(1.0),
                max: None,
            }),
            filters: vec![TradeStatFilter {
                id: "explicit.stat_1".to_owned(),
                value: None,
                disabled: false,
            }],
            disabled: false,
        };
        let count_json = serde_json::to_string(&count_group).unwrap();
        assert!(count_json.contains(r#""type":"count""#));
        assert!(count_json.contains(r#""value":{"min":1.0}"#));

        let and_group = TradeStatGroup {
            group_type: "and".to_owned(),
            value: None,
            filters: Vec::new(),
            disabled: false,
        };
        let and_json = serde_json::to_string(&and_group).unwrap();
        assert!(!and_json.contains(r#""value""#));
    }

    #[test]
    fn encodes_browser_url_and_summarizes_listings() {
        assert_eq!(
            trade2_browser_url("Dawn of the Hunt", Some("abc123")),
            "https://www.pathofexile.com/trade2/search/poe2/Dawn%20of%20the%20Hunt/abc123"
        );
        assert_eq!(TradeStatusFilter::default().option, "securable");
        let req = TradeSearchRequest::by_price_asc(TradeQuery::default());
        let with_q = trade2_browser_url_with_query("Standard", None, Some(&req));
        assert!(with_q.starts_with("https://www.pathofexile.com/trade2/search/poe2/Standard?q="));
        assert!(with_q.contains("securable"));

        let listings = vec![
            TradeListing {
                id: "1".into(),
                account_name: "a".into(),
                amount: 10.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "2".into(),
                account_name: "b".into(),
                amount: 20.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "3".into(),
                account_name: "c".into(),
                amount: 30.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "4".into(),
                account_name: "d".into(),
                amount: 1.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
        ];

        let dist = summarize_listings(&listings).unwrap();
        assert_eq!(dist.currency, "exalted");
        assert_eq!(dist.count, 3);
        assert!((dist.min - 10.0).abs() < f64::EPSILON);
        assert!((dist.median - 20.0).abs() < f64::EPSILON);
        assert!((dist.max - 30.0).abs() < f64::EPSILON);
    }

    #[test]
    fn preferred_currency_selects_chaos_when_represented_and_falls_back_when_rare() {
        let mixed = vec![
            TradeListing {
                id: "1".into(),
                account_name: "a".into(),
                amount: 10.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "2".into(),
                account_name: "b".into(),
                amount: 12.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "3".into(),
                account_name: "c".into(),
                amount: 14.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "4".into(),
                account_name: "d".into(),
                amount: 3.0,
                currency: "chaos".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "5".into(),
                account_name: "e".into(),
                amount: 5.0,
                currency: "chaos".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
        ];
        let chaos = summarize_listings_preferred(&mixed, Some("chaos")).unwrap();
        assert_eq!(chaos.currency, "chaos");
        assert_eq!(chaos.count, 2);

        let divine_only = vec![
            TradeListing {
                id: "1".into(),
                account_name: "a".into(),
                amount: 2.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "2".into(),
                account_name: "b".into(),
                amount: 3.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "3".into(),
                account_name: "c".into(),
                amount: 4.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "4".into(),
                account_name: "d".into(),
                amount: 100.0,
                currency: "chaos".into(),
                indexed: None,
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
        ];
        let fallback = summarize_listings_preferred(&divine_only, Some("chaos")).unwrap();
        assert_eq!(fallback.currency, "divine");
        assert_eq!(fallback.count, 3);
    }

    #[test]
    fn formats_relative_age_and_preserves_hideout_token() {
        let base = parse_iso8601_utc_unix("2026-12-20T18:00:00Z").unwrap();
        assert_eq!(
            format_relative_age(Some("2026-12-20T17:59:58Z"), base),
            "just now"
        );
        assert_eq!(
            format_relative_age(Some("2026-12-20T17:59:30Z"), base),
            "30s ago"
        );
        assert_eq!(
            format_relative_age(Some("2026-12-20T17:48:00Z"), base),
            "12m ago"
        );
        assert_eq!(
            format_relative_age(Some("2026-12-20T16:00:00Z"), base),
            "2h ago"
        );
        assert_eq!(
            format_relative_age(Some("2026-12-17T18:00:00Z"), base),
            "3d ago"
        );
        assert_eq!(format_relative_age(None, base), "—");

        let leap = parse_iso8601_utc_unix("2024-02-29T00:00:00Z").unwrap();
        let mar1 = parse_iso8601_utc_unix("2024-03-01T00:00:00Z").unwrap();
        assert_eq!(mar1 - leap, 86_400);

        let entry = TradeFetchEntry {
            id: "lst1".into(),
            listing: TradeListingDetails {
                indexed: Some("2026-12-20T17:59:00Z".into()),
                account: ListingAccount {
                    name: "seller".into(),
                    last_character_name: None,
                },
                price: Some(ListingPrice {
                    kind: Some("~price".into()),
                    amount: 5.0,
                    currency: "exalted".into(),
                }),
                hideout_token: Some("tok_abc".into()),
                fee: None,
                method: None,
            },
        };
        let grouped = group_listings(&[entry]);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].hideout_token.as_deref(), Some("tok_abc"));
        assert!(grouped[0].has_buyout);

        let buyout_without_token = TradeFetchEntry {
            id: "lst2".into(),
            listing: TradeListingDetails {
                indexed: Some("2026-12-20T17:59:00Z".into()),
                account: ListingAccount {
                    name: "seller2".into(),
                    last_character_name: None,
                },
                price: Some(ListingPrice {
                    kind: Some("~price".into()),
                    amount: 2.0,
                    currency: "exalted".into(),
                }),
                hideout_token: None,
                fee: Some(10_354),
                method: None,
            },
        };
        let grouped_fee = group_listings(&[buyout_without_token]);
        assert_eq!(grouped_fee.len(), 1);
        assert_eq!(grouped_fee[0].hideout_token, None);
        assert!(grouped_fee[0].has_buyout);
    }

    #[test]
    fn encodes_craft_of_exile_poe2_url_and_caps_oversized_input() {
        assert_eq!(
            craft_of_exile_poe2_url("   "),
            "https://beta.craftofexile.com/?game=poe2"
        );
        let url = craft_of_exile_poe2_url("Item Class: Belts\r\nRarity: Rare\r\n+40 to Life");
        assert!(url.starts_with("https://beta.craftofexile.com/?game=poe2&eimport="));
        assert!(url.contains("Item%20Class%3A%20Belts%0ARarity%3A%20Rare%0A%2B40%20to%20Life"));
        assert!(!url.contains("%0D%0A"));

        let huge = "A".repeat(7 * 1024);
        assert_eq!(
            craft_of_exile_poe2_url(&huge),
            "https://beta.craftofexile.com/?game=poe2"
        );
    }
}
