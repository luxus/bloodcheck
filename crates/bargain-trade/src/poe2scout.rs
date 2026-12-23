//! Read-only client for `poe2scout` currency and unique price history.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::blood_http::{HttpRequestSpec, duration_ms, send_http};
use crate::client::validate_url;
use crate::error::TradeError;

pub const DEFAULT_POE2SCOUT_BASE_URL: &str = "https://api.poe2scout.com";
const ALLOWED_SCOUT_HOSTS: &[&str] = &["api.poe2scout.com"];
const MAX_SCOUT_BYTES: usize = 2 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);
const USER_AGENT: &str = "bargain_poe2/0.1 (+https://github.com/luxus/bargain_poe2)";

/// Single price-history point returned by `api.poe2scout.com`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScoutHistoryLog {
    pub price: f64,
    pub time: String,
    #[serde(default)]
    pub quantity: Option<f64>,
}

/// History payload returned for a specific PoE 2 item and reference currency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScoutHistoryResponse {
    #[serde(default)]
    pub logs: Vec<ScoutHistoryLog>,
}

/// HTTPS client for `api.poe2scout.com`.
pub struct Poe2ScoutClient {
    base_url: String,
    allow_loopback_http: bool,
}

impl Poe2ScoutClient {
    /// Creates a production client pinned to `https://api.poe2scout.com`.
    ///
    /// # Errors
    /// Returns [`TradeError::Network`] if HTTP client construction fails.
    pub fn new() -> Result<Self, TradeError> {
        Ok(Self::build(DEFAULT_POE2SCOUT_BASE_URL, false))
    }

    /// Creates a client targeting a loopback mock server for tests.
    ///
    /// # Errors
    /// Returns [`TradeError::InvalidUrl`] if `base_url` is not loopback.
    pub fn with_base_url_for_loopback(base_url: impl Into<String>) -> Result<Self, TradeError> {
        let base = base_url.into();
        let _ = validate_url(&base, ALLOWED_SCOUT_HOSTS, true)?;
        Ok(Self::build(base.trim_end_matches('/'), true))
    }

    fn build(base_url: &str, allow_loopback_http: bool) -> Self {
        Self {
            base_url: base_url.to_owned(),
            allow_loopback_http,
        }
    }

    /// Fetches recent price history for `item_id` in `league` relative to `reference_currency`.
    ///
    /// # Errors
    /// Returns [`TradeError`] on invalid URLs, oversized bodies, API errors, or transport failures.
    pub fn fetch_item_history(
        &self,
        league: &str,
        item_id: u64,
        reference_currency: &str,
        log_count: u32,
    ) -> Result<ScoutHistoryResponse, TradeError> {
        let raw_url = format!(
            "{}/poe2/Leagues/{league}/Items/{item_id}/History?logCount={log_count}&referenceCurrency={reference_currency}",
            self.base_url
        );
        let url = validate_url(&raw_url, ALLOWED_SCOUT_HOSTS, self.allow_loopback_http)?;
        let headers = vec![("User-Agent".to_owned(), USER_AGENT.to_owned())];
        let resp = send_http(&HttpRequestSpec {
            method: "GET",
            url: &url,
            headers: &headers,
            body: None,
            is_json_body: false,
            connect_ms: duration_ms(CONNECT_TIMEOUT),
            headers_ms: duration_ms(TOTAL_TIMEOUT),
            total_ms: duration_ms(TOTAL_TIMEOUT),
            idle_ms: duration_ms(TOTAL_TIMEOUT),
            max_bytes: MAX_SCOUT_BYTES as u64,
            max_redirects: 0,
            allowed_hosts: ALLOWED_SCOUT_HOSTS,
            allow_loopback_http: self.allow_loopback_http,
        })?;
        let status = resp.status;
        if resp.is_redirection() {
            return Err(TradeError::InvalidUrl(format!(
                "refused HTTP redirect ({status}) from poe2scout"
            )));
        }
        let is_ok = resp.is_success();
        let body = resp.text()?;
        if !is_ok {
            return Err(TradeError::ApiError {
                status,
                code: None,
                message: body.chars().take(160).collect(),
            });
        }
        serde_json::from_str(&body).map_err(|err| TradeError::ApiError {
            status: 200,
            code: None,
            message: format!("invalid poe2scout JSON: {err}"),
        })
    }
}
