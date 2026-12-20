//! Path of Exile 2 `trade2` API client, rate limiter, cookie store, and `poe2scout` client.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod client;
pub mod credentials;
pub mod error;
pub mod models;
pub mod poe2scout;
pub mod rate_limit;

pub use client::{DEFAULT_TRADE_BASE_URL, TradeClient, detect_cloudflare_challenge, validate_url};
pub use credentials::{CredentialsStore, TradeCredentials, parse_curl_credentials};
pub use error::TradeError;
pub use models::{
    EquipmentFilters, ExchangeQuery, ExchangeRequest, ExchangeResponse, FilterOption, FilterRange,
    FilterSection, LeagueInfo, LeaguesResponse, ListingAccount, ListingPrice, MapFilters,
    MiscFilters, PriceCheckResult, PriceDistribution, ReqFilters, TradeFetchEntry,
    TradeFetchResponse, TradeFilters, TradeListing, TradeListingDetails, TradeQuery,
    TradeSearchRequest, TradeSearchResponse, TradeStatFilter, TradeStatGroup, TradeStatusFilter,
    TypeFilters, group_listings, summarize_listings, summarize_listings_preferred,
    trade2_browser_url, trade2_browser_url_with_query,
};
pub use poe2scout::{
    DEFAULT_POE2SCOUT_BASE_URL, Poe2ScoutClient, ScoutHistoryLog, ScoutHistoryResponse,
};
pub use rate_limit::{RateLimiter, RateRuleSpec, RateRuleState, parse_rate_limit_header};
