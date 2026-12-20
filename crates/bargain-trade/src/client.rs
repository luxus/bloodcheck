//! Strict HTTPS `trade2` client with trust boundaries, rate limiting, and Cloudflare detection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use reqwest::header::{COOKIE, HeaderMap, HeaderName, HeaderValue, RETRY_AFTER, USER_AGENT};
use reqwest::{Client, Method, Response, StatusCode, redirect};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;
use url::Url;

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

/// Validates scheme, absence of userinfo, and host allowlist before sending a request.
///
/// # Errors
/// Returns [`TradeError::InvalidUrl`] if any boundary check fails.
pub fn validate_url(
    raw: &str,
    allowed_hosts: &[&str],
    allow_loopback_http: bool,
) -> Result<Url, TradeError> {
    let url = Url::parse(raw).map_err(|err| TradeError::InvalidUrl(err.to_string()))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(TradeError::InvalidUrl("userinfo is forbidden".into()));
    }
    let Some(host) = url.host_str() else {
        return Err(TradeError::InvalidUrl("missing host".into()));
    };

    let is_loopback = matches!(host, "127.0.0.1" | "::1" | "[::1]" | "localhost");
    match url.scheme() {
        "https" => {}
        "http" if allow_loopback_http && is_loopback => {}
        other => {
            return Err(TradeError::InvalidUrl(format!(
                "unsupported scheme `{other}`"
            )));
        }
    }

    let allowed = allowed_hosts
        .iter()
        .any(|candidate| host.eq_ignore_ascii_case(candidate))
        || (allow_loopback_http && is_loopback);
    if !allowed {
        return Err(TradeError::InvalidUrl(format!(
            "host `{host}` is not in allowlist"
        )));
    }

    Ok(url)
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
    http: Client,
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
    /// Returns [`TradeError::Network`] or [`TradeError::CredentialsIo`] if client
    /// or header construction fails.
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
        let mut default_headers = HeaderMap::new();
        let ua = credentials.validated_user_agent()?;
        let ua_val = HeaderValue::from_str(ua)
            .map_err(|err| TradeError::CredentialsIo(format!("invalid User-Agent: {err}")))?;
        default_headers.insert(USER_AGENT, ua_val);

        if let Some(cookie) = credentials.cookie_header()? {
            let cookie_val = HeaderValue::from_str(&cookie)
                .map_err(|err| TradeError::CredentialsIo(format!("invalid Cookie: {err}")))?;
            default_headers.insert(COOKIE, cookie_val);
        }

        let http = Client::builder()
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .default_headers(default_headers)
            .build()
            .map_err(|err| TradeError::Network(err.to_string()))?;

        Ok(Self {
            http,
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
    pub async fn fetch_leagues(&self) -> Result<Vec<LeagueInfo>, TradeError> {
        let url = format!("{}/api/trade2/data/leagues", self.base_url);
        let resp: LeaguesResponse = self
            .send_json(
                Method::GET,
                &url,
                "data",
                None::<&()>,
                DEFAULT_MAX_BODY_BYTES,
                None,
            )
            .await?;
        Ok(resp.result)
    }

    /// Fetches the raw `trade2/data/stats` JSON (capped at 16 MiB).
    ///
    /// # Errors
    /// Returns a [`TradeError`] on failure or oversized response.
    pub async fn fetch_stats_json(&self) -> Result<String, TradeError> {
        let url = format!("{}/api/trade2/data/stats", self.base_url);
        self.send_text(
            Method::GET,
            &url,
            "data",
            None::<&()>,
            DATA_MAX_BODY_BYTES,
            None,
        )
        .await
    }

    /// Fetches the raw `trade2/data/items` JSON (capped at 16 MiB).
    ///
    /// # Errors
    /// Returns a [`TradeError`] on failure or oversized response.
    pub async fn fetch_items_json(&self) -> Result<String, TradeError> {
        let url = format!("{}/api/trade2/data/items", self.base_url);
        self.send_text(
            Method::GET,
            &url,
            "data",
            None::<&()>,
            DATA_MAX_BODY_BYTES,
            None,
        )
        .await
    }

    /// Submits a `trade2` search query.
    ///
    /// # Errors
    /// Returns a [`TradeError`] with `search_url` attached on Cloudflare challenge.
    pub async fn search(
        &self,
        league: &str,
        request: &TradeSearchRequest,
    ) -> Result<TradeSearchResponse, TradeError> {
        let encoded_league = encode_segment(league);
        let url = format!("{}/api/trade2/search/{encoded_league}", self.base_url);
        let browser_url = trade2_browser_url_with_query(league, None, Some(request));
        self.send_json(
            Method::POST,
            &url,
            "search",
            Some(request),
            DEFAULT_MAX_BODY_BYTES,
            Some(browser_url),
        )
        .await
    }

    /// Fetches listing details in chunks of 10 IDs.
    ///
    /// # Errors
    /// Returns a [`TradeError`] if any fetch chunk fails.
    pub async fn fetch_listings(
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
                encode_segment(query_id)
            );
            let resp: TradeFetchResponse = self
                .send_json(
                    Method::GET,
                    &url,
                    "fetch",
                    None::<&()>,
                    DEFAULT_MAX_BODY_BYTES,
                    Some(browser_url.clone()),
                )
                .await?;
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
    pub async fn exchange(
        &self,
        league: &str,
        request: &ExchangeRequest,
    ) -> Result<ExchangeResponse, TradeError> {
        let url = format!(
            "{}/api/trade2/exchange/{}",
            self.base_url,
            encode_segment(league)
        );
        self.send_json(
            Method::POST,
            &url,
            "exchange",
            Some(request),
            DEFAULT_MAX_BODY_BYTES,
            Some(trade2_browser_url(league, None)),
        )
        .await
    }

    /// Runs `search` followed by `fetch` (up to `max_fetch` listing IDs) and summarises prices.
    ///
    /// # Errors
    /// Returns a [`TradeError`] if search or fetch fails.
    pub async fn search_and_fetch(
        &self,
        league: &str,
        request: &TradeSearchRequest,
        max_fetch: usize,
    ) -> Result<PriceCheckResult, TradeError> {
        self.search_and_fetch_with_currency(league, request, max_fetch, None)
            .await
    }

    /// Runs `search` followed by `fetch` and summarises prices, preferring `preferred_currency`
    /// when meaningfully represented in the fetched listings.
    ///
    /// # Errors
    /// Returns a [`TradeError`] if search or fetch fails.
    pub async fn search_and_fetch_with_currency(
        &self,
        league: &str,
        request: &TradeSearchRequest,
        max_fetch: usize,
        preferred_currency: Option<&str>,
    ) -> Result<PriceCheckResult, TradeError> {
        let search_resp = self.search(league, request).await?;
        let slice_len = search_resp.result.len().min(max_fetch);
        let raw_entries = self
            .fetch_listings(league, &search_resp.id, &search_resp.result[..slice_len])
            .await?;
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
    pub async fn travel_to_hideout(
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
        let mut extra = HeaderMap::new();
        extra.insert(
            HeaderName::from_static("x-requested-with"),
            HeaderValue::from_static("XMLHttpRequest"),
        );
        if let Ok(origin_val) = HeaderValue::from_str(&self.base_url) {
            extra.insert(HeaderName::from_static("origin"), origin_val);
        }
        if let Some(referer) = referer_url
            && validate_url(referer, ALLOWED_TRADE_HOSTS, self.allow_loopback_http).is_ok()
            && let Ok(ref_val) = HeaderValue::from_str(referer)
        {
            extra.insert(HeaderName::from_static("referer"), ref_val);
        }

        let payload = serde_json::json!({ "token": token });
        let _ = self
            .send_text_with_headers(
                Method::POST,
                &url,
                "whisper",
                Some(&payload),
                DEFAULT_MAX_BODY_BYTES,
                referer_url.map(str::to_owned),
                Some(&extra),
            )
            .await?;
        Ok(())
    }

    /// Returns a reference to the redacted credentials configured on this client.
    #[must_use]
    pub fn credentials(&self) -> &TradeCredentials {
        &self.credentials
    }

    async fn send_json<B, T>(
        &self,
        method: Method,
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
        let text = self
            .send_text(method, raw_url, policy, body, max_bytes, browser_url)
            .await?;
        serde_json::from_str(&text).map_err(|err| TradeError::ApiError {
            status: 200,
            code: None,
            message: format!("invalid JSON response: {err}"),
        })
    }

    async fn send_text<B>(
        &self,
        method: Method,
        raw_url: &str,
        policy: &str,
        body: Option<&B>,
        max_bytes: usize,
        browser_url: Option<String>,
    ) -> Result<String, TradeError>
    where
        B: serde::Serialize,
    {
        self.send_text_with_headers(method, raw_url, policy, body, max_bytes, browser_url, None)
            .await
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "internal HTTP helper keeps rate-limiting and trust-boundary checks in one place"
    )]
    async fn send_text_with_headers<B>(
        &self,
        method: Method,
        raw_url: &str,
        policy: &str,
        body: Option<&B>,
        max_bytes: usize,
        browser_url: Option<String>,
        extra_headers: Option<&HeaderMap>,
    ) -> Result<String, TradeError>
    where
        B: serde::Serialize,
    {
        let url = validate_url(raw_url, ALLOWED_TRADE_HOSTS, self.allow_loopback_http)?;

        for attempt in 0..=1u8 {
            let mut limiter = self.limiter.lock().await;
            let wait = limiter.wait_duration(policy, Instant::now());
            if !wait.is_zero() {
                tokio::time::sleep(wait).await;
            }
            limiter.record_request(policy, Instant::now());

            let mut req = self.http.request(method.clone(), url.clone());
            if let Some(headers) = extra_headers {
                req = req.headers(headers.clone());
            }
            if let Some(payload) = body {
                req = req.json(payload);
            }

            let resp = req
                .send()
                .await
                .map_err(|err| TradeError::Network(err.to_string()))?;

            let status = resp.status();
            let header_pairs = collect_header_pairs(resp.headers());
            if header_pairs
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("x-rate-limit-rules"))
            {
                self.last_response_authenticated.store(
                    has_account_rate_limit_rule(&header_pairs),
                    Ordering::Relaxed,
                );
            }
            let cf_mitigated = resp
                .headers()
                .get("cf-mitigated")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            let retry_after = parse_retry_after(resp.headers());

            limiter.update_from_headers(policy, &header_pairs, Instant::now());

            if status == StatusCode::TOO_MANY_REQUESTS {
                let wait_secs = retry_after.unwrap_or(5);
                limiter.record_429(policy, wait_secs, Instant::now());
                drop(limiter);
                if self.auto_retry_429 && attempt == 0 {
                    tokio::time::sleep(Duration::from_secs(wait_secs)).await;
                    continue;
                }
                return Err(TradeError::RateLimited {
                    retry_after_secs: wait_secs,
                    rule: None,
                });
            }
            drop(limiter);

            let text = read_response_limited(resp, max_bytes).await?;

            if status.is_redirection() {
                return Err(TradeError::InvalidUrl(format!(
                    "refused HTTP redirect ({status}) from trade API"
                )));
            }
            if status == StatusCode::UNAUTHORIZED {
                return Err(TradeError::SessionExpired);
            }
            if detect_cloudflare_challenge(status.as_u16(), cf_mitigated.as_deref(), &text) {
                return Err(TradeError::CloudflareChallenge {
                    search_url: browser_url,
                });
            }
            if !status.is_success() {
                return Err(parse_api_error(status.as_u16(), &text));
            }

            return Ok(text);
        }

        Err(TradeError::RateLimited {
            retry_after_secs: 5,
            rule: None,
        })
    }
}

/// Reads an HTTP response body enforcing a hard byte cap before allocating full output.
///
/// # Errors
/// Returns [`TradeError::ResponseTooLarge`] or [`TradeError::Network`].
pub(crate) async fn read_response_limited(
    mut resp: Response,
    max_bytes: usize,
) -> Result<String, TradeError> {
    if let Some(len) = resp.content_length()
        && len > max_bytes as u64
    {
        return Err(TradeError::ResponseTooLarge { max_bytes });
    }

    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| TradeError::Network(err.to_string()))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(TradeError::ResponseTooLarge { max_bytes });
        }
        out.extend_from_slice(&chunk);
    }

    String::from_utf8(out).map_err(|err| TradeError::Network(format!("non-UTF-8 body: {err}")))
}

fn collect_header_pairs(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
        .collect()
}

fn parse_retry_after(headers: &HeaderMap) -> Option<u64> {
    headers
        .get(RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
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

fn encode_segment(raw: &str) -> String {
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
