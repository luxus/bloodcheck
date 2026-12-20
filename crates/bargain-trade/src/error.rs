//! Honest, distinct error variants for GGG `trade2`, `poe2scout`, and credentials I/O.

use std::error::Error;
use std::fmt;

/// Distinct failure modes for Path of Exile 2 trade requests and credential storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TradeError {
    /// Upstream returned a Cloudflare challenge (`403`); fall back to opening
    /// `search_url` in the system browser.
    CloudflareChallenge { search_url: Option<String> },
    /// Upstream rate limit hit (`429`); wait at least `retry_after_secs`.
    RateLimited {
        retry_after_secs: u64,
        rule: Option<String>,
    },
    /// Session cookies (`POESESSID` / `cf_clearance`) were rejected or expired (`401`).
    SessionExpired,
    /// Target URL violated scheme, authority, userinfo, or host allowlist rules.
    InvalidUrl(String),
    /// Upstream response exceeded the hard streaming byte cap.
    ResponseTooLarge { max_bytes: usize },
    /// Structured or unexpected non-2xx API error response.
    ApiError {
        status: u16,
        code: Option<i64>,
        message: String,
    },
    /// Local credential store read/write/permission failure.
    CredentialsIo(String),
    /// Local economy cache read/write/serialization failure.
    CacheIo(String),
    /// Transport-level failure (DNS, TLS, connection reset, or timeout).
    Network(String),
}

impl fmt::Display for TradeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CloudflareChallenge {
                search_url: Some(url),
            } => write!(
                f,
                "Cloudflare challenge received (HTTP 403); open search in browser: {url}"
            ),
            Self::CloudflareChallenge { search_url: None } => write!(
                f,
                "Cloudflare challenge received (HTTP 403); open search in browser"
            ),
            Self::RateLimited {
                retry_after_secs,
                rule: Some(rule),
            } => write!(
                f,
                "trade API rate limit hit (HTTP 429, rule={rule}); retry after {retry_after_secs}s"
            ),
            Self::RateLimited {
                retry_after_secs,
                rule: None,
            } => write!(
                f,
                "trade API rate limit hit (HTTP 429); retry after {retry_after_secs}s"
            ),
            Self::SessionExpired => write!(
                f,
                "trade session expired (HTTP 401); update POESESSID, cf_clearance, and User-Agent"
            ),
            Self::InvalidUrl(detail) => write!(f, "invalid URL rejected: {detail}"),
            Self::ResponseTooLarge { max_bytes } => {
                write!(f, "response exceeded {max_bytes} byte limit")
            }
            Self::ApiError {
                status,
                code: Some(code),
                message,
            } => write!(f, "trade API error (HTTP {status}, code {code}): {message}"),
            Self::ApiError {
                status,
                code: None,
                message,
            } => write!(f, "trade API error (HTTP {status}): {message}"),
            Self::CredentialsIo(detail) => write!(f, "credentials store error: {detail}"),
            Self::CacheIo(detail) => write!(f, "economy cache error: {detail}"),
            Self::Network(detail) => write!(f, "network error: {detail}"),
        }
    }
}

impl Error for TradeError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_distinguish_causes() {
        let cf = TradeError::CloudflareChallenge {
            search_url: Some("https://www.pathofexile.com/trade2/search/poe2/Standard".into()),
        }
        .to_string();
        let rl = TradeError::RateLimited {
            retry_after_secs: 60,
            rule: Some("ip".into()),
        }
        .to_string();
        let auth = TradeError::SessionExpired.to_string();
        let net = TradeError::Network("connection refused".into()).to_string();

        assert!(cf.contains("Cloudflare") && cf.contains("403") && cf.contains("trade2"));
        assert!(rl.contains("429") && rl.contains("60s") && rl.contains("ip"));
        assert!(auth.contains("401") && auth.contains("POESESSID"));
        assert!(net.contains("network error") && !net.contains("403") && !net.contains("401"));
    }
}
