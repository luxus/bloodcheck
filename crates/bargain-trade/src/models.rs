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
    pub ar: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ev: Option<FilterRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub es: Option<FilterRange>,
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
}

/// Miscellaneous item state filters.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct MiscFilters {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrupted: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<FilterOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sanctified: Option<FilterOption>,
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
        out.push(TradeListing {
            id: entry.id.clone(),
            account_name: entry.listing.account.name.clone(),
            amount: price.amount,
            currency: price.currency.clone(),
            indexed: entry.listing.indexed.clone(),
            listed_times: 1,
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
            },
            TradeListing {
                id: "2".into(),
                account_name: "b".into(),
                amount: 20.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "3".into(),
                account_name: "c".into(),
                amount: 30.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "4".into(),
                account_name: "d".into(),
                amount: 1.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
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
            },
            TradeListing {
                id: "2".into(),
                account_name: "b".into(),
                amount: 12.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "3".into(),
                account_name: "c".into(),
                amount: 14.0,
                currency: "exalted".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "4".into(),
                account_name: "d".into(),
                amount: 3.0,
                currency: "chaos".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "5".into(),
                account_name: "e".into(),
                amount: 5.0,
                currency: "chaos".into(),
                indexed: None,
                listed_times: 1,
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
            },
            TradeListing {
                id: "2".into(),
                account_name: "b".into(),
                amount: 3.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "3".into(),
                account_name: "c".into(),
                amount: 4.0,
                currency: "divine".into(),
                indexed: None,
                listed_times: 1,
            },
            TradeListing {
                id: "4".into(),
                account_name: "d".into(),
                amount: 100.0,
                currency: "chaos".into(),
                indexed: None,
                listed_times: 1,
            },
        ];
        let fallback = summarize_listings_preferred(&divine_only, Some("chaos")).unwrap();
        assert_eq!(fallback.currency, "divine");
        assert_eq!(fallback.count, 3);
    }
}
