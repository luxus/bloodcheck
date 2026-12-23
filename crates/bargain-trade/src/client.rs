//! Strict HTTPS `trade2` client with trust boundaries, rate limiting, and Cloudflare detection.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

use crate::blood_http::{
    HttpRequestSpec, duration_ms, merge_headers, percent_encode_component, send_http,
    validate_url_blood,
};
use crate::credentials::TradeCredentials;
use crate::error::TradeError;
use crate::models::{
    ExchangeRequest, ExchangeResponse, LeagueInfo, LeaguesResponse, PriceCheckResult,
    TradeFetchEntry, TradeFetchResponse, TradeSearchRequest, TradeSearchResponse, group_listings,
    summarize_listings_preferred, trade2_browser_url, trade2_browser_url_with_query,
};
use crate::rate_limit::RateLimiter;

pub const DEFAULT_TRADE_BASE_URL: &str = "https://www.pathofexile.com";
const ALLOWED_TRADE_HOSTS: &[&str] = &["www.pathofexile.com"];
const DEFAULT_MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const DATA_MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const FETCH_CHUNK_SIZE: usize = 10;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(20);

/// Validates scheme, absence of userinfo, and host allowlist before sending a request.
///
/// # Errors
/// Returns [`TradeError::InvalidUrl`] if any boundary check fails.
pub fn validate_url(
    raw: &str,
    allowed_hosts: &[&str],
    allow_loopback_http: bool,
) -> Result<String, TradeError> {
    validate_url_blood(raw, allowed_hosts, allow_loopback_http)
}

/// Detects whether an HTTP response is a Cloudflare challenge page.
#[must_use]
pub fn detect_cloudflare_challenge(status: u16, cf_mitigated: Option<&str>, body: &str) -> bool {
    if status != 403 {
        return false;
    }
    if cf_mitigated.is_some_and(|v| v.eq_ignore_ascii_case("challenge")) {
        return true;
    }
    let lower = body.to_ascii_lowercase();
    lower.contains("cf-challenge")
        || lower.contains("just a moment...")
        || lower.contains("challenge-platform")
}

/// Serialised, rate-limited HTTP client for GGG's `trade2` API.
pub struct TradeClient {
    default_headers: Vec<(String, String)>,
    base_url: String,
    allow_loopback_http: bool,
    credentials: TradeCredentials,
    limiter: Mutex<RateLimiter>,
    auto_retry_429: bool,
    last_response_authenticated: AtomicBool,
}

impl TradeClient {
    /// Creates a production client pinned to `https://www.pathofexile.com`.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if header construction fails.
    pub fn new(credentials: TradeCredentials) -> Result<Self, TradeError> {
        Self::build(DEFAULT_TRADE_BASE_URL, false, credentials)
    }

    /// Creates a client pointing at a loopback mock server for hermetic testing.
    ///
    /// # Errors
    /// Returns [`TradeError::InvalidUrl`] if `base_url` is not a loopback HTTP/HTTPS origin.
    pub fn with_base_url_for_loopback(
        base_url: impl Into<String>,
        credentials: TradeCredentials,
    ) -> Result<Self, TradeError> {
        let base = base_url.into();
        let _ = validate_url(&base, ALLOWED_TRADE_HOSTS, true)?;
        Self::build(base.trim_end_matches('/'), true, credentials)
    }

    /// Enables or disables waiting out a single `429 Retry-After` penalty automatically.
    #[must_use]
    pub const fn with_auto_retry_429(mut self, enabled: bool) -> Self {
        self.auto_retry_429 = enabled;
        self
    }

    fn build(
        base_url: &str,
        allow_loopback_http: bool,
        credentials: TradeCredentials,
    ) -> Result<Self, TradeError> {
        let mut default_headers = Vec::new();
        let ua = credentials.validated_user_agent()?;
        validate_header_value("User-Agent", ua)?;
        default_headers.push(("User-Agent".to_owned(), ua.to_owned()));

        if let Some(cookie) = credentials.cookie_header()? {
            validate_header_value("Cookie", &cookie)?;
            default_headers.push(("Cookie".to_owned(), cookie));
        }

        Ok(Self {
            default_headers,
            base_url: base_url.to_owned(),
            allow_loopback_http,
            credentials,
            limiter: Mutex::new(RateLimiter::new()),
            auto_retry_429: false,
            last_response_authenticated: AtomicBool::new(false),
        })
    }

    /// Fetches available PoE 2 leagues.
    ///
    /// # Errors
    /// Returns a [`TradeError`] describing Cloudflare, rate-limit, auth, or network failure.
    pub fn fetch_leagues(&self) -> Result<Vec<LeagueInfo>, TradeError> {
        let url = format!("{}/api/trade2/data/leagues", self.base_url);
        let resp: LeaguesResponse = self.send_json(
            "GET",
            &url,
            "data",
            None::<&()>,
            DEFAULT_MAX_BODY_BYTES,
            None,
        )?;
        Ok(resp.result)
    }

    /// Fetches the raw `trade2/data/stats` JSON (capped at 16 MiB).
    ///
    /// # Errors
    /// Returns a [`TradeError`] on failure or oversized response.
    pub fn fetch_stats_json(&self) -> Result<String, TradeError> {
        let url = format!("{}/api/trade2/data/stats", self.base_url);
        self.send_text("GET", &url, "data", None::<&()>, DATA_MAX_BODY_BYTES, None)
    }

    /// Fetches the raw `trade2/data/items` JSON (capped at 16 MiB).
    ///
    /// # Errors
    /// Returns a [`TradeError`] on failure or oversized response.
    pub fn fetch_items_json(&self) -> Result<String, TradeError> {
        let url = format!("{}/api/trade2/data/items", self.base_url);
        self.send_text("GET", &url, "data", None::<&()>, DATA_MAX_BODY_BYTES, None)
    }

    /// Submits a `trade2` search query.
    ///
    /// # Errors
    /// Returns a [`TradeError`] with `search_url` attached on Cloudflare challenge.
    pub fn search(
        &self,
        league: &str,
        request: &TradeSearchRequest,
    ) -> Result<TradeSearchResponse, TradeError> {
        let encoded_league = percent_encode_component(league);
        let url = format!("{}/api/trade2/search/{encoded_league}", self.base_url);
        let browser_url = trade2_browser_url_with_query(league, None, Some(request));
        self.send_json(
            "POST",
            &url,
            "search",
            Some(request),
            DEFAULT_MAX_BODY_BYTES,
            Some(browser_url),
        )
    }

    /// Fetches listing details in chunks of 10 IDs.
    ///
    /// # Errors
    /// Returns a [`TradeError`] if any fetch chunk fails.
    pub fn fetch_listings(
        &self,
        league: &str,
        query_id: &str,
        ids: &[String],
    ) -> Result<Vec<TradeFetchEntry>, TradeError> {
        let mut entries = Vec::new();
        let browser_url = trade2_browser_url(league, Some(query_id));
        for chunk in ids.chunks(FETCH_CHUNK_SIZE) {
            if chunk.is_empty() {
                continue;
            }
            let joined = chunk.join(",");
            let url = format!(
                "{}/api/trade2/fetch/{joined}?query={}&realm=poe2",
                self.base_url,
                percent_encode_component(query_id)
            );
            let resp: TradeFetchResponse = self.send_json(
                "GET",
                &url,
                "fetch",
                None::<&()>,
                DEFAULT_MAX_BODY_BYTES,
                Some(browser_url.clone()),
            )?;
            for entry in resp.result.into_iter().flatten() {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    /// Submits a bulk currency exchange query.
    ///
    /// # Errors
    /// Returns a [`TradeError`] on failure.
    pub fn exchange(
        &self,
        league: &str,
        request: &ExchangeRequest,
    ) -> Result<ExchangeResponse, TradeError> {
        let url = format!(
            "{}/api/trade2/exchange/{}",
            self.base_url,
            percent_encode_component(league)
        );
        self.send_json(
            "POST",
            &url,
            "exchange",
            Some(request),
            DEFAULT_MAX_BODY_BYTES,
            Some(trade2_browser_url(league, None)),
        )
    }

    /// Runs `search` followed by `fetch` (up to `max_fetch` listing IDs) and summarises prices.
    ///
    /// # Errors
    /// Returns a [`TradeError`] if search or fetch fails.
    pub fn search_and_fetch(
        &self,
        league: &str,
        request: &TradeSearchRequest,
        max_fetch: usize,
    ) -> Result<PriceCheckResult, TradeError> {
        self.search_and_fetch_with_currency(league, request, max_fetch, None)
    }

    /// Runs `search` followed by `fetch` and summarises prices, preferring `preferred_currency`
    /// when meaningfully represented in the fetched listings.
    ///
    /// # Errors
    /// Returns a [`TradeError`] if search or fetch fails.
    pub fn search_and_fetch_with_currency(
        &self,
        league: &str,
        request: &TradeSearchRequest,
        max_fetch: usize,
        preferred_currency: Option<&str>,
    ) -> Result<PriceCheckResult, TradeError> {
        let search_resp = self.search(league, request)?;
        let slice_len = search_resp.result.len().min(max_fetch);
        let raw_entries =
            self.fetch_listings(league, &search_resp.id, &search_resp.result[..slice_len])?;
        let listings = group_listings(&raw_entries);
        let distribution = summarize_listings_preferred(&listings, preferred_currency);
        let browser_url = trade2_browser_url(league, Some(&search_resp.id));
        let session_authenticated = self.last_response_authenticated.load(Ordering::Relaxed)
            || listings.iter().any(|l| l.hideout_token.is_some());

        Ok(PriceCheckResult {
            query_id: search_resp.id,
            total: search_resp.total,
            browser_url,
            listings,
            distribution,
            session_authenticated,
        })
    }

    /// Sends a user-initiated hideout travel request via `POST /api/trade2/whisper`.
    ///
    /// Strictly requires configured `POESESSID` credentials and never logs or includes
    /// `hideout_token` in error messages.
    ///
    /// # Errors
    /// Returns [`TradeError::SessionExpired`] when `POESESSID` is missing or rejected,
    /// or another [`TradeError`] on API, Cloudflare, rate-limit, or network failure.
    pub fn travel_to_hideout(
        &self,
        hideout_token: &str,
        referer_url: Option<&str>,
    ) -> Result<(), TradeError> {
        let token = hideout_token.trim();
        if token.is_empty() {
            return Err(TradeError::ApiError {
                status: 400,
                code: None,
                message: "listing has no hideout token".into(),
            });
        }
        if self
            .credentials
            .poesessid
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        {
            return Err(TradeError::SessionExpired);
        }

        let url = format!("{}/api/trade2/whisper", self.base_url);
        let mut extra = vec![
            ("X-Requested-With".to_owned(), "XMLHttpRequest".to_owned()),
            ("Origin".to_owned(), self.base_url.clone()),
        ];
        if let Some(referer) = referer_url
            && validate_url(referer, ALLOWED_TRADE_HOSTS, self.allow_loopback_http).is_ok()
            && validate_header_value("Referer", referer).is_ok()
        {
            extra.push(("Referer".to_owned(), referer.to_owned()));
        }

        let payload = serde_json::json!({ "token": token });
        let _ = self.send_text_with_headers(
            "POST",
            &url,
            "whisper",
            Some(&payload),
            DEFAULT_MAX_BODY_BYTES,
            referer_url.map(str::to_owned),
            &extra,
        )?;
        Ok(())
    }

    /// Returns a reference to the redacted credentials configured on this client.
    #[must_use]
    pub fn credentials(&self) -> &TradeCredentials {
        &self.credentials
    }

    fn send_json<B, T>(
        &self,
        method: &str,
        raw_url: &str,
        policy: &str,
        body: Option<&B>,
        max_bytes: usize,
        browser_url: Option<String>,
    ) -> Result<T, TradeError>
    where
        B: serde::Serialize,
        T: DeserializeOwned,
    {
        let text = self.send_text(method, raw_url, policy, body, max_bytes, browser_url)?;
        serde_json::from_str(&text).map_err(|err| TradeError::ApiError {
            status: 200,
            code: None,
            message: format!("invalid JSON response: {err}"),
        })
    }

    fn send_text<B>(
        &self,
        method: &str,
        raw_url: &str,
        policy: &str,
        body: Option<&B>,
        max_bytes: usize,
        browser_url: Option<String>,
    ) -> Result<String, TradeError>
    where
        B: serde::Serialize,
    {
        self.send_text_with_headers(method, raw_url, policy, body, max_bytes, browser_url, &[])
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal HTTP helper keeps rate-limiting and trust-boundary checks in one place"
    )]
    fn send_text_with_headers<B>(
        &self,
        method: &str,
        raw_url: &str,
        policy: &str,
        body: Option<&B>,
        max_bytes: usize,
        browser_url: Option<String>,
        extra_headers: &[(String, String)],
    ) -> Result<String, TradeError>
    where
        B: serde::Serialize,
    {
        let url = validate_url(raw_url, ALLOWED_TRADE_HOSTS, self.allow_loopback_http)?;
        let headers = merge_headers(&self.default_headers, extra_headers);
        let body_json = body
            .map(serde_json::to_string)
            .transpose()
            .map_err(|err| TradeError::Network(format!("serialize request JSON: {err}")))?;

        for attempt in 0..=1u8 {
            let mut limiter = self
                .limiter
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let wait = limiter.wait_duration(policy, Instant::now());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
            limiter.record_request(policy, Instant::now());

            let resp = send_http(&HttpRequestSpec {
                method,
                url: &url,
                headers: &headers,
                body: body_json.as_deref(),
                is_json_body: body_json.is_some(),
                connect_ms: duration_ms(CONNECT_TIMEOUT),
                headers_ms: duration_ms(TOTAL_TIMEOUT),
                total_ms: duration_ms(TOTAL_TIMEOUT),
                idle_ms: duration_ms(TOTAL_TIMEOUT),
                max_bytes: max_bytes as u64,
                max_redirects: 0,
                allowed_hosts: ALLOWED_TRADE_HOSTS,
                allow_loopback_http: self.allow_loopback_http,
            })?;

            let status = resp.status;
            if resp
                .headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("x-rate-limit-rules"))
            {
                self.last_response_authenticated.store(
                    has_account_rate_limit_rule(&resp.headers),
                    Ordering::Relaxed,
                );
            }
            let cf_mitigated = resp.header("cf-mitigated").map(str::to_owned);
            let retry_after = resp
                .header("retry-after")
                .and_then(|s| s.trim().parse::<u64>().ok());

            limiter.update_from_headers(policy, &resp.headers, Instant::now());

            if status == 429 {
                let wait_secs = retry_after.unwrap_or(5);
                limiter.record_429(policy, wait_secs, Instant::now());
                drop(limiter);
                if self.auto_retry_429 && attempt == 0 {
                    std::thread::sleep(Duration::from_secs(wait_secs));
                    continue;
                }
                return Err(TradeError::RateLimited {
                    retry_after_secs: wait_secs,
                    rule: None,
                });
            }
            drop(limiter);

            let is_redir = resp.is_redirection();
            let is_ok = resp.is_success();
            let text = resp.text()?;

            if is_redir {
                return Err(TradeError::InvalidUrl(format!(
                    "refused HTTP redirect ({status}) from trade API"
                )));
            }
            if status == 401 {
                return Err(TradeError::SessionExpired);
            }
            if detect_cloudflare_challenge(status, cf_mitigated.as_deref(), &text) {
                return Err(TradeError::CloudflareChallenge {
                    search_url: browser_url,
                });
            }
            if !is_ok {
                return Err(parse_api_error(status, &text));
            }

            return Ok(text);
        }

        Err(TradeError::RateLimited {
            retry_after_secs: 5,
            rule: None,
        })
    }
}

fn validate_header_value(name: &str, value: &str) -> Result<(), TradeError> {
    if value.bytes().any(|b| b < 0x20 && b != b'\t' || b == 0x7f) {
        return Err(TradeError::CredentialsIo(format!(
            "invalid {name}: contains control byte"
        )));
    }
    Ok(())
}

fn parse_api_error(status: u16, body: &str) -> TradeError {
    #[derive(serde::Deserialize)]
    struct Envelope {
        error: Option<Inner>,
    }
    #[derive(serde::Deserialize)]
    struct Inner {
        code: Option<i64>,
        message: Option<String>,
    }

    if let Ok(env) = serde_json::from_str::<Envelope>(body)
        && let Some(inner) = env.error
    {
        return TradeError::ApiError {
            status,
            code: inner.code,
            message: inner.message.unwrap_or_else(|| "unknown API error".into()),
        };
    }

    let snippet: String = body.chars().take(160).collect();
    TradeError::ApiError {
        status,
        code: None,
        message: snippet,
    }
}

fn has_account_rate_limit_rule(headers: &[(String, String)]) -> bool {
    headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("x-rate-limit-rules")
            && value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("account"))
    })
}

#[cfg(test)]
mod tests {
    use super::has_account_rate_limit_rule;

    #[test]
    fn detects_account_rate_limit_rule() {
        assert!(has_account_rate_limit_rule(&[(
            "x-rate-limit-rules".into(),
            "Account".into(),
        )]));
        assert!(has_account_rate_limit_rule(&[(
            "X-Rate-Limit-Rules".into(),
            "Ip, Account".into(),
        )]));
        assert!(!has_account_rate_limit_rule(&[(
            "x-rate-limit-rules".into(),
            "Ip".into(),
        )]));
        assert!(!has_account_rate_limit_rule(&[]));
    }
}
