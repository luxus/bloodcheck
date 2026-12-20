//! Path of Exile 2 `trade2` API and `poe2scout` client error foundations.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::error::Error;
use std::fmt;

/// Distinct failure modes for GGG trade requests.
///
/// Cloudflare challenges (`403`), rate limits (`429`), expired sessions (`401`),
/// and transport errors remain strictly separate so the overlay can pick the
/// honest recovery path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TradeError {
    /// Upstream returned a Cloudflare challenge (`403`); fall back to opening
    /// the prepared search URL in the system browser.
    CloudflareChallenge,
    /// Upstream rate limit reached (`429`); wait at least `retry_after_secs`.
    RateLimited { retry_after_secs: u64 },
    /// Session cookies (`POESESSID` / `cf_clearance`) were rejected or expired.
    SessionExpired,
    /// Transport-level failure (DNS, TLS, connection reset, or timeout).
    Network(String),
}

impl fmt::Display for TradeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CloudflareChallenge => {
                write!(
                    f,
                    "Cloudflare challenge received (HTTP 403); open search in browser"
                )
            }
            Self::RateLimited { retry_after_secs } => {
                write!(
                    f,
                    "trade API rate limit hit (HTTP 429); retry after {retry_after_secs}s"
                )
            }
            Self::SessionExpired => {
                write!(
                    f,
                    "trade session expired (HTTP 401); update cookies and User-Agent"
                )
            }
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
        let cf = TradeError::CloudflareChallenge.to_string();
        let rl = TradeError::RateLimited {
            retry_after_secs: 60,
        }
        .to_string();
        let auth = TradeError::SessionExpired.to_string();
        let net = TradeError::Network("connection refused".into()).to_string();

        assert!(cf.contains("Cloudflare") && cf.contains("403"));
        assert!(rl.contains("429") && rl.contains("60s"));
        assert!(auth.contains("401") && auth.contains("cookies"));
        assert!(net.contains("network error") && !net.contains("403") && !net.contains("401"));
    }
}
