//! Path of Exile 2 `trade2` API client, rate limiter, cookie store, and `poe2scout` client.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod blood_http;
pub mod client;
pub mod credentials;
pub mod economy;
pub mod error;
pub mod icons;
pub mod models;
pub mod poe2scout;
pub mod rate_limit;
pub mod updater;

pub use client::{DEFAULT_TRADE_BASE_URL, TradeClient, detect_cloudflare_challenge, validate_url};
pub use credentials::{CredentialsStore, TradeCredentials, parse_curl_credentials};
pub use economy::{
    CurrencyRates, DEFAULT_ECONOMY_TTL_SECS, DEFAULT_POE_NINJA_BASE_URL,
    DEFAULT_POE2SCOUT_ECONOMY_BASE_URL, EconomyCacheStore, EconomyClient, EconomyEntry,
    EconomySnapshot, EconomySource, POE_NINJA_EXCHANGE_CATEGORIES, POE2SCOUT_UNIQUE_CATEGORIES,
    STARTUP_ECONOMY_MIN_AGE_SECS, StatsCacheStore, league_cache_slug, now_unix_secs,
    parse_ninja_exchange_overview, parse_scout_uniques,
};
pub use error::TradeError;
pub use icons::{
    ALLOWED_ICON_HOSTS, IconCacheStore, IconHttpClient, MAX_ICON_BYTES, build_icon_client,
    fetch_icon_bytes, icon_cache_key, icon_extension, normalize_icon_url,
};
pub use models::{
    EquipmentFilters, ExchangeQuery, ExchangeRequest, ExchangeResponse, FilterOption, FilterRange,
    FilterSection, LeagueInfo, LeaguesResponse, ListingAccount, ListingPrice, MapFilters,
    MiscFilters, PriceCheckResult, PriceDistribution, ReqFilters, TradeFetchEntry,
    TradeFetchResponse, TradeFilters, TradeListing, TradeListingDetails, TradeQuery,
    TradeQueryFilters, TradeSearchRequest, TradeSearchResponse, TradeStatFilter, TradeStatGroup,
    TradeStatusFilter, TypeFilters, craft_of_exile_poe2_url, format_relative_age, group_listings,
    poe2db_url, poe2wiki_url, summarize_listings, summarize_listings_preferred, trade2_browser_url,
    trade2_browser_url_with_query,
};
pub use poe2scout::{
    DEFAULT_POE2SCOUT_BASE_URL, Poe2ScoutClient, ScoutHistoryLog, ScoutHistoryResponse,
};
pub use rate_limit::{RateLimiter, RateRuleSpec, RateRuleState, parse_rate_limit_header};
pub use updater::{
    ALLOWED_UPDATE_HOSTS, GITHUB_API_LATEST_URL, GITHUB_REPO, ManagedChannel, RELEASES_URL,
    ReleaseAssetInfo, ReleaseInfo, UpdateTarget, detect_update_target, detect_update_target_from,
    download_and_verify_asset, fetch_latest_release, parse_sha256_file, release_notes_url,
    sha256_hex, swap_binary, sweep_stale_update_artifacts, tag_is_newer, verify_sha256,
};
