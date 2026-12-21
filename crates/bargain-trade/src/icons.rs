//! Lazy disk-backed icon fetcher and cache restricted to official PoE 2 image CDNs.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::{Client, Url, redirect};

use crate::client::validate_url;
use crate::error::TradeError;
use crate::updater::sha256_hex;

pub const ALLOWED_ICON_HOSTS: &[&str] = &["web.poecdn.com", "assets.poe.ninja"];
pub const MAX_ICON_BYTES: usize = 512 * 1024;
const ICON_TIMEOUT: Duration = Duration::from_secs(12);
const POE_CDN_BASE: &str = "https://web.poecdn.com";

/// Validates and normalizes an upstream icon URL (prepending `web.poecdn.com` for GGG relative paths).
#[must_use]
pub fn normalize_icon_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed.starts_with("/gen/image/") {
        format!("{POE_CDN_BASE}{trimmed}")
    } else if trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        return None;
    };
    validate_url(&candidate, ALLOWED_ICON_HOSTS, false)
        .ok()
        .map(Url::into)
}

/// Returns a deterministic SHA-256 hex key safe for local cache filenames.
#[must_use]
pub fn icon_cache_key(url: &str) -> String {
    sha256_hex(url.as_bytes())
}

/// Picks a cache file extension from the icon URL path (defaults to `".png"`).
#[must_use]
pub fn icon_extension(url: &str) -> &'static str {
    let path_only = url.split(['?', '#']).next().unwrap_or(url);
    if path_only.to_ascii_lowercase().ends_with(".webp") {
        ".webp"
    } else {
        ".png"
    }
}

/// Disk-backed cache for downloaded PoE 2 item and currency icons (`$XDG_CACHE_HOME/bargain_poe2/icons`).
pub struct IconCacheStore;

impl IconCacheStore {
    /// Resolves `$XDG_CACHE_HOME/bargain_poe2/icons` (falling back to `$HOME/.cache/bargain_poe2/icons`).
    #[must_use]
    pub fn cache_dir() -> Option<PathBuf> {
        let base = crate::economy::EconomyCacheStore::cache_dir()?;
        Some(base.join("icons"))
    }

    /// Returns the deterministic local cache path for `url`.
    #[must_use]
    pub fn path_for_url(url: &str) -> Option<PathBuf> {
        Self::cache_dir().map(|dir| Self::path_in_dir(&dir, url))
    }

    /// Returns the local cache path for `url` inside an explicit directory.
    #[must_use]
    pub fn path_in_dir(dir: &Path, url: &str) -> PathBuf {
        let key = icon_cache_key(url);
        let ext = icon_extension(url);
        dir.join(format!("{key}{ext}"))
    }

    /// Loads cached icon bytes from disk if present and within [`MAX_ICON_BYTES`].
    #[must_use]
    pub fn load_cached(url: &str) -> Option<Vec<u8>> {
        let path = Self::path_for_url(url)?;
        Self::load_from_path(&path)
    }

    /// Loads cached icon bytes from an explicit file path.
    #[must_use]
    pub fn load_from_path(path: &Path) -> Option<Vec<u8>> {
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ICON_BYTES as u64 {
            return None;
        }
        fs::read(path).ok()
    }

    /// Atomically writes icon bytes to `$XDG_CACHE_HOME/bargain_poe2/icons/`.
    ///
    /// # Errors
    /// Returns [`TradeError::CacheIo`] on directory creation, write, or rename errors.
    pub fn save_cached(url: &str, bytes: &[u8]) -> Result<PathBuf, TradeError> {
        let dir = Self::cache_dir()
            .ok_or_else(|| TradeError::CacheIo("XDG_CACHE_HOME and HOME are unset".into()))?;
        Self::save_in_dir(&dir, url, bytes)
    }

    /// Atomically writes icon bytes inside `dir` via a sibling `.tmp` file.
    ///
    /// # Errors
    /// Returns [`TradeError::CacheIo`] on filesystem failure.
    pub fn save_in_dir(dir: &Path, url: &str, bytes: &[u8]) -> Result<PathBuf, TradeError> {
        if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES {
            return Err(TradeError::ResponseTooLarge {
                max_bytes: MAX_ICON_BYTES,
            });
        }
        fs::create_dir_all(dir)
            .map_err(|err| TradeError::CacheIo(format!("mkdir {}: {err}", dir.display())))?;
        let target = Self::path_in_dir(dir, url);
        let tmp = dir.join(format!(
            ".{}.tmp.{}",
            icon_cache_key(url),
            std::process::id()
        ));
        let mut file = fs::File::create(&tmp)
            .map_err(|err| TradeError::CacheIo(format!("create {}: {err}", tmp.display())))?;
        let res = (|| -> Result<(), TradeError> {
            file.write_all(bytes)
                .map_err(|err| TradeError::CacheIo(format!("write icon: {err}")))?;
            file.sync_all()
                .map_err(|err| TradeError::CacheIo(format!("sync icon: {err}")))?;
            drop(file);
            fs::rename(&tmp, &target)
                .map_err(|err| TradeError::CacheIo(format!("rename icon: {err}")))?;
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        res?;
        Ok(target)
    }
}

/// Builds an HTTP client configured with strict HTTPS icon-CDN redirect validation.
///
/// # Errors
/// Returns [`TradeError::Network`] if the client cannot be constructed.
pub fn build_icon_client() -> Result<Client, TradeError> {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 4 {
            return attempt.error("too many redirects");
        }
        let host = attempt.url().host_str().unwrap_or_default();
        if attempt.url().scheme() == "https" && ALLOWED_ICON_HOSTS.contains(&host) {
            attempt.follow()
        } else {
            attempt.error("redirect to disallowed icon host")
        }
    });
    Client::builder()
        .timeout(ICON_TIMEOUT)
        .redirect(policy)
        .user_agent("bargain_poe2/icons")
        .build()
        .map_err(|err| TradeError::Network(format!("icon HTTP client init: {err}")))
}

/// Downloads a single icon from an allowlisted PoE 2 CDN URL with size and MIME checks.
///
/// # Errors
/// Returns [`TradeError`] on disallowed URLs, non-2xx responses, oversized bodies, or transport errors.
pub async fn fetch_icon_bytes(client: &Client, raw_url: &str) -> Result<Vec<u8>, TradeError> {
    let url = validate_url(raw_url, ALLOWED_ICON_HOSTS, false)?;
    let mut resp = client
        .get(url)
        .send()
        .await
        .map_err(|err| TradeError::Network(format!("icon GET failed: {err}")))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(TradeError::ApiError {
            status: status.as_u16(),
            code: None,
            message: format!("icon download failed for {raw_url}"),
        });
    }
    if let Some(ct) = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    {
        let lower = ct.to_ascii_lowercase();
        if !lower.starts_with("image/") && !lower.starts_with("application/octet-stream") {
            return Err(TradeError::Network(format!(
                "unexpected icon content-type: {ct}"
            )));
        }
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| TradeError::Network(format!("icon stream read: {err}")))?
    {
        if buf.len().saturating_add(chunk.len()) > MAX_ICON_BYTES {
            return Err(TradeError::ResponseTooLarge {
                max_bytes: MAX_ICON_BYTES,
            });
        }
        buf.extend_from_slice(&chunk);
    }
    if buf.is_empty() {
        return Err(TradeError::Network("empty icon response".into()));
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_restricts_icon_urls() {
        assert_eq!(
            normalize_icon_url("/gen/image/abc/Currency.png").as_deref(),
            Some("https://web.poecdn.com/gen/image/abc/Currency.png")
        );
        assert_eq!(
            normalize_icon_url("https://assets.poe.ninja/poe2/items/orb.webp").as_deref(),
            Some("https://assets.poe.ninja/poe2/items/orb.webp")
        );
        assert_eq!(normalize_icon_url("https://evil.example/icon.png"), None);
        assert_eq!(
            normalize_icon_url("http://web.poecdn.com/gen/image/x.png"),
            None
        );
        assert_eq!(normalize_icon_url("   "), None);
    }

    #[test]
    fn icon_cache_round_trips_and_picks_extension() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://assets.poe.ninja/poe2/items/stackablecurrency/exalted.webp";
        assert_eq!(icon_extension(url), ".webp");
        assert_eq!(
            icon_extension("https://web.poecdn.com/gen/image/foo.png?scale=1"),
            ".png"
        );
        let saved = IconCacheStore::save_in_dir(dir.path(), url, b"RIFFtest").unwrap();
        assert!(saved.extension().is_some_and(|e| e == "webp"));
        assert_eq!(
            IconCacheStore::load_from_path(&saved).as_deref(),
            Some(b"RIFFtest".as_slice())
        );
    }
}
