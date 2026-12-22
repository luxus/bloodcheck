//! Cached `poe.ninja` exchange economy and `poe2scout` unique price-history client.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, Url, redirect};
use serde::{Deserialize, Serialize};

use crate::client::{read_response_limited, validate_url};
use crate::error::TradeError;

pub const DEFAULT_POE_NINJA_BASE_URL: &str = "https://poe.ninja";
pub const DEFAULT_POE2SCOUT_ECONOMY_BASE_URL: &str = "https://api.poe2scout.com";
const ALLOWED_ECONOMY_HOSTS: &[&str] = &["poe.ninja", "api.poe2scout.com"];
const MAX_ECONOMY_BYTES: usize = 4 * 1024 * 1024;
pub const DEFAULT_ECONOMY_TTL_SECS: u64 = 86_400;
pub const STARTUP_ECONOMY_MIN_AGE_SECS: u64 = 300;

pub const POE_NINJA_EXCHANGE_CATEGORIES: &[&str] = &[
    "Currency",
    "Fragments",
    "Abyss",
    "UncutGems",
    "LineageSupportGems",
    "Essences",
    "SoulCores",
    "Idols",
    "Runes",
    "Ritual",
    "Expedition",
    "Delirium",
    "Breach",
];

pub const POE2SCOUT_UNIQUE_CATEGORIES: &[&str] = &[
    "armour",
    "weapon",
    "accessory",
    "flask",
    "jewel",
    "sanctum",
    "map",
];

/// Upstream economy data source for an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EconomySource {
    PoeNinja,
    Poe2Scout,
}

impl EconomySource {
    /// Short display label used inside popup pills.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PoeNinja => "poe.ninja",
            Self::Poe2Scout => "poe2scout",
        }
    }
}

/// Normalized economy valuation and recent sparkline history for a currency or unique item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EconomyEntry {
    pub name: String,
    pub base_type: Option<String>,
    pub category: String,
    pub source: EconomySource,
    pub chaos_value: f64,
    pub exalted_value: f64,
    pub divine_value: f64,
    pub sparkline: Vec<f64>,
    #[serde(default)]
    pub sparkline_days: Option<u16>,
    pub change_pct: Option<f64>,
    pub volume: Option<f64>,
    #[serde(default)]
    pub volume_currency: Option<String>,
    pub details_url: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
}

/// Cached per-league snapshot combining `poe.ninja` exchange items and `poe2scout` uniques.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EconomySnapshot {
    pub league: String,
    pub updated_at_unix: u64,
    pub divine_to_exalted: f64,
    pub divine_to_chaos: f64,
    pub ninja_count: usize,
    pub scout_count: usize,
    pub entries: Vec<EconomyEntry>,
}

impl EconomySnapshot {
    /// Looks up an item by case-insensitive exact name, preferring matching `base_type` if given.
    #[must_use]
    pub fn lookup(&self, name: &str, base_type: Option<&str>) -> Option<&EconomyEntry> {
        let needle = name.trim();
        if needle.is_empty() {
            return None;
        }
        let mut fallback = None;
        for entry in &self.entries {
            if !entry.name.eq_ignore_ascii_case(needle) {
                continue;
            }
            if let Some(bt) = base_type {
                let bt_trimmed = bt.trim();
                if !bt_trimmed.is_empty()
                    && entry
                        .base_type
                        .as_deref()
                        .is_some_and(|e_bt| e_bt.eq_ignore_ascii_case(bt_trimmed))
                {
                    return Some(entry);
                }
            }
            if fallback.is_none() {
                fallback = Some(entry);
            }
        }
        fallback
    }

    /// Returns whether this snapshot is older than `ttl_secs`.
    #[must_use]
    pub const fn is_stale(&self, now_unix: u64, ttl_secs: u64) -> bool {
        now_unix.saturating_sub(self.updated_at_unix) >= ttl_secs
    }

    /// Formats a compact human-readable age relative to `now_unix`.
    #[must_use]
    pub fn format_age(updated_at_unix: u64, now_unix: u64) -> String {
        let age = now_unix.saturating_sub(updated_at_unix);
        if age < 60 {
            "just now".to_owned()
        } else if age < 3600 {
            format!("{} min ago", age / 60)
        } else if age < 86_400 {
            format!("{} h ago", age / 3600)
        } else {
            format!("{} d ago", age / 86_400)
        }
    }
}

/// Returns current UNIX timestamp in seconds.
#[must_use]
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Converts a league name into a safe lowercase alphanumeric/underscore slug.
#[must_use]
pub fn league_cache_slug(league: &str) -> String {
    let mut out = String::new();
    let mut last_sep = false;
    for ch in league.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_sep = false;
        } else if !last_sep && !out.is_empty() {
            out.push('_');
            last_sep = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "standard".to_owned()
    } else {
        out
    }
}

/// Converts a league name to `poe.ninja` URL slug format (`"conquerors-of-wraeclast"`).
fn ninja_league_slug(league: &str) -> String {
    league_cache_slug(league).replace('_', "-")
}

/// Resolves the platform cache directory from candidate environment variables.
fn resolve_cache_dir(
    local_appdata: Option<&std::ffi::OsStr>,
    appdata: Option<&std::ffi::OsStr>,
    userprofile: Option<&std::ffi::OsStr>,
    xdg_cache: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
    is_windows: bool,
) -> Option<PathBuf> {
    if is_windows {
        if let Some(local) = local_appdata.filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(local).join("bargain_poe2").join("cache"));
        }
        if let Some(roaming) = appdata.filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(roaming).join("bargain_poe2").join("cache"));
        }
        return userprofile
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join(".cache").join("bargain_poe2"));
    }
    if let Some(xdg) = xdg_cache.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("bargain_poe2"));
    }
    home.filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(".cache").join("bargain_poe2"))
}

pub(crate) const fn cache_dir_missing_error() -> &'static str {
    #[cfg(windows)]
    {
        "LOCALAPPDATA, APPDATA, and USERPROFILE are unset"
    }
    #[cfg(not(windows))]
    {
        "XDG_CACHE_HOME and HOME are unset"
    }
}

/// Disk-backed cache for per-league [`EconomySnapshot`] JSON files.
pub struct EconomyCacheStore;

impl EconomyCacheStore {
    /// Resolves `%LOCALAPPDATA%\bargain_poe2\cache` on Windows or `$XDG_CACHE_HOME/bargain_poe2` on Unix.
    #[must_use]
    pub fn cache_dir() -> Option<PathBuf> {
        let local_appdata = std::env::var_os("LOCALAPPDATA");
        let appdata = std::env::var_os("APPDATA");
        let userprofile = std::env::var_os("USERPROFILE");
        let xdg_cache = std::env::var_os("XDG_CACHE_HOME");
        let home = std::env::var_os("HOME");
        resolve_cache_dir(
            local_appdata.as_deref(),
            appdata.as_deref(),
            userprofile.as_deref(),
            xdg_cache.as_deref(),
            home.as_deref(),
            cfg!(windows),
        )
    }

    /// Returns the cache file path for `league`.
    #[must_use]
    pub fn path_for_league(league: &str) -> Option<PathBuf> {
        let slug = league_cache_slug(league);
        Self::cache_dir().map(|dir| dir.join(format!("economy_{slug}.json")))
    }

    /// Loads the cached snapshot for `league` if present.
    ///
    /// # Errors
    /// Returns [`TradeError::Io`] on unreadable or malformed cache files.
    pub fn load_for_league(league: &str) -> Result<Option<EconomySnapshot>, TradeError> {
        let Some(path) = Self::path_for_league(league) else {
            return Ok(None);
        };
        Self::load_from_path(&path)
    }

    /// Loads a snapshot from an explicit file path.
    ///
    /// # Errors
    /// Returns [`TradeError::Io`] if reading or JSON decoding fails.
    pub fn load_from_path(path: &Path) -> Result<Option<EconomySnapshot>, TradeError> {
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(path).map_err(|err| {
            TradeError::CacheIo(format!("read economy cache {}: {err}", path.display()))
        })?;
        let snap: EconomySnapshot = serde_json::from_str(&raw).map_err(|err| {
            TradeError::CacheIo(format!("parse economy cache {}: {err}", path.display()))
        })?;
        Ok(Some(snap))
    }

    /// Atomically persists `snapshot` under the default cache directory.
    ///
    /// # Errors
    /// Returns [`TradeError::Io`] if the cache directory cannot be determined or written.
    pub fn save(snapshot: &EconomySnapshot) -> Result<PathBuf, TradeError> {
        let path = Self::path_for_league(&snapshot.league)
            .ok_or_else(|| TradeError::CacheIo(cache_dir_missing_error().into()))?;
        Self::save_to_path(&path, snapshot)?;
        Ok(path)
    }

    /// Atomically writes `snapshot` to `path` via a sibling `.tmp` file.
    ///
    /// # Errors
    /// Returns [`TradeError::Io`] if serialization or filesystem writes fail.
    pub fn save_to_path(path: &Path, snapshot: &EconomySnapshot) -> Result<(), TradeError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                TradeError::CacheIo(format!(
                    "create economy cache dir {}: {err}",
                    parent.display()
                ))
            })?;
        }
        let json = serde_json::to_string(snapshot)
            .map_err(|err| TradeError::CacheIo(format!("serialize economy cache: {err}")))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|err| {
            TradeError::CacheIo(format!("write economy temp {}: {err}", tmp.display()))
        })?;
        fs::rename(&tmp, path).map_err(|err| {
            TradeError::CacheIo(format!("rename economy cache {}: {err}", path.display()))
        })?;
        Ok(())
    }
}

const STATS_MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;

/// Disk cache for raw GGG `/api/trade2/data/stats` JSON (updated alongside the 24h economy sync).
pub struct StatsCacheStore;

impl StatsCacheStore {
    /// Returns the default cache file path (`~/.cache/bargain_poe2/trade2_stats.json`).
    #[must_use]
    pub fn default_path() -> Option<PathBuf> {
        EconomyCacheStore::cache_dir().map(|dir| dir.join("trade2_stats.json"))
    }

    /// Loads cached stats JSON and its modification time (Unix seconds) if present.
    ///
    /// # Errors
    /// Returns [`TradeError::CacheIo`] on unreadable or oversized cache files.
    pub fn load_default() -> Result<Option<(String, u64)>, TradeError> {
        let Some(path) = Self::default_path() else {
            return Ok(None);
        };
        Self::load_from_path(&path)
    }

    /// Loads cached stats JSON and its modification time (Unix seconds) from `path`.
    ///
    /// # Errors
    /// Returns [`TradeError::CacheIo`] on unreadable or oversized cache files.
    pub fn load_from_path(path: &Path) -> Result<Option<(String, u64)>, TradeError> {
        if !path.exists() {
            return Ok(None);
        }
        let meta = fs::metadata(path).map_err(|err| {
            TradeError::CacheIo(format!("stat stats cache {}: {err}", path.display()))
        })?;
        if meta.len() > STATS_MAX_CACHE_BYTES as u64 {
            return Err(TradeError::CacheIo(format!(
                "stats cache {} exceeds size cap",
                path.display()
            )));
        }
        let updated_at = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let raw = fs::read_to_string(path).map_err(|err| {
            TradeError::CacheIo(format!("read stats cache {}: {err}", path.display()))
        })?;
        Ok(Some((raw, updated_at)))
    }

    /// Atomically persists raw stats JSON under the default cache directory.
    ///
    /// # Errors
    /// Returns [`TradeError::CacheIo`] if the cache directory cannot be determined or written.
    pub fn save(json: &str) -> Result<PathBuf, TradeError> {
        let path = Self::default_path()
            .ok_or_else(|| TradeError::CacheIo(cache_dir_missing_error().into()))?;
        Self::save_to_path(&path, json)?;
        Ok(path)
    }

    /// Atomically writes raw stats JSON to `path` via a sibling `.tmp` file.
    ///
    /// # Errors
    /// Returns [`TradeError::CacheIo`] if filesystem writes fail.
    pub fn save_to_path(path: &Path, json: &str) -> Result<(), TradeError> {
        if json.len() > STATS_MAX_CACHE_BYTES {
            return Err(TradeError::CacheIo("stats payload exceeds size cap".into()));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                TradeError::CacheIo(format!(
                    "create stats cache dir {}: {err}",
                    parent.display()
                ))
            })?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|err| {
            TradeError::CacheIo(format!("write stats temp {}: {err}", tmp.display()))
        })?;
        fs::rename(&tmp, path).map_err(|err| {
            TradeError::CacheIo(format!("rename stats cache {}: {err}", path.display()))
        })?;
        Ok(())
    }

    /// Returns `true` when cached stats are older than `ttl_secs`.
    #[must_use]
    pub const fn is_stale(updated_at_unix: u64, now_unix: u64, ttl_secs: u64) -> bool {
        now_unix.saturating_sub(updated_at_unix) >= ttl_secs
    }
}

/// HTTPS client aggregating `poe.ninja` exchange economy and `poe2scout` unique prices.
pub struct EconomyClient {
    http: Client,
    ninja_base: String,
    scout_base: String,
    allow_loopback_http: bool,
}

impl EconomyClient {
    /// Creates a production client pinned to `https://poe.ninja` and `https://api.poe2scout.com`.
    ///
    /// # Errors
    /// Returns [`TradeError::Network`] if HTTP client construction fails.
    pub fn new() -> Result<Self, TradeError> {
        Self::build(
            DEFAULT_POE_NINJA_BASE_URL,
            DEFAULT_POE2SCOUT_ECONOMY_BASE_URL,
            false,
        )
    }

    /// Creates a client pointing at loopback mock servers for tests.
    ///
    /// # Errors
    /// Returns [`TradeError::InvalidUrl`] if either URL is not loopback HTTP(S).
    pub fn with_base_urls_for_loopback(
        ninja_base: impl Into<String>,
        scout_base: impl Into<String>,
    ) -> Result<Self, TradeError> {
        let ninja = ninja_base.into();
        let scout = scout_base.into();
        let _ = validate_url(&ninja, ALLOWED_ECONOMY_HOSTS, true)?;
        let _ = validate_url(&scout, ALLOWED_ECONOMY_HOSTS, true)?;
        Self::build(
            ninja.trim_end_matches('/'),
            scout.trim_end_matches('/'),
            true,
        )
    }

    fn build(ninja_base: &str, scout_base: &str, allow_loopback: bool) -> Result<Self, TradeError> {
        let http = Client::builder()
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(12))
            .user_agent("bargain_poe2/0.1 (+https://github.com/luxus/bargain_poe2)")
            .build()
            .map_err(|err| TradeError::Network(err.to_string()))?;
        Ok(Self {
            http,
            ninja_base: ninja_base.to_owned(),
            scout_base: scout_base.to_owned(),
            allow_loopback_http: allow_loopback,
        })
    }

    async fn get_limited(&self, raw_url: &str, source_label: &str) -> Result<String, TradeError> {
        let url = validate_url(raw_url, ALLOWED_ECONOMY_HOSTS, self.allow_loopback_http)?;
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|err| TradeError::Network(format!("{source_label}: {err}")))?;
        let status = resp.status();
        if status.is_redirection() {
            return Err(TradeError::InvalidUrl(format!(
                "refused HTTP redirect ({status}) from {source_label}"
            )));
        }
        let body = read_response_limited(resp, MAX_ECONOMY_BYTES).await?;
        if !status.is_success() {
            return Err(TradeError::ApiError {
                status: status.as_u16(),
                code: None,
                message: format!("{source_label} HTTP {status}"),
            });
        }
        Ok(body)
    }

    /// Fetches a full [`EconomySnapshot`] combining `poe.ninja` exchange and `poe2scout` uniques.
    ///
    /// # Errors
    /// Returns [`TradeError`] only when both upstream sources fail to return any entries.
    pub async fn fetch_league_snapshot(&self, league: &str) -> Result<EconomySnapshot, TradeError> {
        let mut entries = Vec::new();
        let mut last_err: Option<TradeError> = None;
        let mut div_to_ex = 0.0_f64;
        let mut div_to_chaos = 0.0_f64;
        let league_slug = ninja_league_slug(league);

        let mut ninja_count = 0usize;
        for cat in POE_NINJA_EXCHANGE_CATEGORIES {
            let url = match build_ninja_url(&self.ninja_base, league, cat) {
                Ok(u) => u,
                Err(err) => {
                    last_err = Some(err);
                    continue;
                }
            };
            match self.get_limited(&url, "poe.ninja").await {
                Ok(body) => match parse_ninja_exchange_overview(&body, cat, &league_slug) {
                    Ok((parsed_entries, rates)) => {
                        if *cat == "Currency" {
                            if rates.divine_to_exalted > 0.0 {
                                div_to_ex = rates.divine_to_exalted;
                            }
                            if rates.divine_to_chaos > 0.0 {
                                div_to_chaos = rates.divine_to_chaos;
                            }
                        }
                        ninja_count += parsed_entries.len();
                        entries.extend(parsed_entries);
                    }
                    Err(err) => last_err = Some(err),
                },
                Err(err) => last_err = Some(err),
            }
        }

        let scout_rates = self
            .fetch_scout_league_rates(league)
            .await
            .unwrap_or_else(|err| {
                last_err = Some(err);
                None
            });
        let effective_div_ex = scout_rates
            .map(|r| r.divine_to_exalted)
            .filter(|v| *v > 0.0)
            .unwrap_or(div_to_ex);
        let effective_div_chaos = scout_rates
            .map(|r| r.divine_to_chaos)
            .filter(|v| *v > 0.0)
            .unwrap_or(div_to_chaos);
        if div_to_ex <= 0.0 {
            div_to_ex = effective_div_ex;
        }
        if div_to_chaos <= 0.0 {
            div_to_chaos = effective_div_chaos;
        }

        let mut scout_count = 0usize;
        for cat in POE2SCOUT_UNIQUE_CATEGORIES {
            let url = match build_scout_uniques_url(&self.scout_base, league, cat) {
                Ok(u) => u,
                Err(err) => {
                    last_err = Some(err);
                    continue;
                }
            };
            match self.get_limited(&url, "poe2scout").await {
                Ok(body) => {
                    match parse_scout_uniques(&body, cat, effective_div_ex, effective_div_chaos) {
                        Ok(parsed_entries) => {
                            scout_count += parsed_entries.len();
                            entries.extend(parsed_entries);
                        }
                        Err(err) => last_err = Some(err),
                    }
                }
                Err(err) => last_err = Some(err),
            }
        }

        if entries.is_empty()
            && let Some(err) = last_err
        {
            return Err(err);
        }

        Ok(EconomySnapshot {
            league: league.to_owned(),
            updated_at_unix: now_unix_secs(),
            divine_to_exalted: div_to_ex,
            divine_to_chaos: div_to_chaos,
            ninja_count,
            scout_count,
            entries,
        })
    }

    async fn fetch_scout_league_rates(
        &self,
        league: &str,
    ) -> Result<Option<CurrencyRates>, TradeError> {
        let url = format!("{}/poe2/Leagues", self.scout_base);
        let body = self.get_limited(&url, "poe2scout").await?;
        let leagues: Vec<ScoutLeagueDto> =
            serde_json::from_str(&body).map_err(|err| TradeError::ApiError {
                status: 200,
                code: None,
                message: format!("invalid poe2scout leagues JSON: {err}"),
            })?;
        let matched = leagues
            .into_iter()
            .find(|l| l.value.eq_ignore_ascii_case(league.trim()));
        Ok(matched.map(|l| CurrencyRates {
            divine_to_exalted: l.divine_price.unwrap_or(0.0),
            divine_to_chaos: l.chaos_divine_price.unwrap_or(0.0),
        }))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurrencyRates {
    pub divine_to_exalted: f64,
    pub divine_to_chaos: f64,
}

fn build_ninja_url(base: &str, league: &str, category: &str) -> Result<String, TradeError> {
    let mut url = Url::parse(&format!(
        "{base}/poe2/api/economy/exchange/current/overview"
    ))
    .map_err(|err| TradeError::InvalidUrl(err.to_string()))?;
    url.query_pairs_mut()
        .append_pair("league", league)
        .append_pair("type", category);
    Ok(url.into())
}

fn build_scout_uniques_url(base: &str, league: &str, category: &str) -> Result<String, TradeError> {
    let mut url = Url::parse(base).map_err(|err| TradeError::InvalidUrl(err.to_string()))?;
    url.path_segments_mut()
        .map_err(|()| TradeError::InvalidUrl("poe2scout base URL cannot be a base".into()))?
        .extend(["poe2", "Leagues", league, "Uniques", "ByCategory"]);
    url.query_pairs_mut()
        .append_pair("category", category)
        .append_pair("page", "1")
        .append_pair("perPage", "250");
    Ok(url.into())
}

#[derive(Deserialize)]
struct NinjaOverviewDto {
    #[serde(default)]
    core: NinjaCoreDto,
    #[serde(default)]
    lines: Vec<NinjaLineDto>,
    #[serde(default)]
    items: Vec<NinjaItemDto>,
}

#[derive(Default, Deserialize)]
struct NinjaCoreDto {
    #[serde(default)]
    primary: String,
    #[serde(default)]
    rates: HashMap<String, f64>,
}

#[derive(Deserialize)]
struct NinjaLineDto {
    id: String,
    #[serde(rename = "primaryValue", default)]
    primary_value: f64,
    #[serde(rename = "volumePrimaryValue")]
    volume_primary_value: Option<f64>,
    #[serde(default)]
    sparkline: Option<NinjaSparklineDto>,
}

#[derive(Deserialize)]
struct NinjaSparklineDto {
    #[serde(rename = "totalChange")]
    total_change: Option<f64>,
    #[serde(default)]
    data: Vec<Option<f64>>,
}

#[derive(Deserialize)]
struct NinjaItemDto {
    id: String,
    name: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(rename = "detailsId", default)]
    details_id: Option<String>,
    #[serde(default)]
    image: Option<String>,
}

/// Parses a `poe.ninja` PoE 2 exchange overview payload into normalized entries.
///
/// # Errors
/// Returns [`TradeError::ApiError`] if the JSON payload is invalid.
pub fn parse_ninja_exchange_overview(
    body: &str,
    fallback_category: &str,
    league_slug: &str,
) -> Result<(Vec<EconomyEntry>, CurrencyRates), TradeError> {
    let dto: NinjaOverviewDto = serde_json::from_str(body).map_err(|err| TradeError::ApiError {
        status: 200,
        code: None,
        message: format!("invalid poe.ninja JSON: {err}"),
    })?;

    let rate = |cur: &str| -> f64 {
        if dto.core.primary.eq_ignore_ascii_case(cur) {
            1.0
        } else {
            dto.core.rates.get(cur).copied().unwrap_or(0.0)
        }
    };
    let div_rate = rate("divine");
    let ex_rate = rate("exalted");
    let chaos_rate = rate("chaos");
    let rates = CurrencyRates {
        divine_to_exalted: if div_rate > 0.0 {
            ex_rate / div_rate
        } else {
            0.0
        },
        divine_to_chaos: if div_rate > 0.0 {
            chaos_rate / div_rate
        } else {
            0.0
        },
    };

    let item_meta: HashMap<&str, &NinjaItemDto> =
        dto.items.iter().map(|it| (it.id.as_str(), it)).collect();

    let mut entries = Vec::with_capacity(dto.lines.len());
    for line in dto.lines {
        if !line.primary_value.is_finite() || line.primary_value <= 0.0 {
            continue;
        }
        let meta = item_meta.get(line.id.as_str()).copied();
        let name = meta.map_or_else(|| line.id.clone(), |m| m.name.clone());
        let category = meta
            .and_then(|m| m.category.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| fallback_category.to_owned());
        let details_url = meta
            .and_then(|m| m.details_id.as_deref())
            .filter(|d| !d.is_empty())
            .map(|d| format!("https://poe.ninja/poe2/economy/{league_slug}/{d}"));
        let icon_url = meta
            .and_then(|m| m.image.as_deref())
            .and_then(crate::icons::normalize_icon_url);

        let (sparkline, change_pct): (Vec<f64>, Option<f64>) = match line.sparkline {
            Some(sp) => (
                sp.data
                    .into_iter()
                    .flatten()
                    .filter(|v| v.is_finite())
                    .collect(),
                sp.total_change.filter(|v| v.is_finite()),
            ),
            None => (Vec::new(), None),
        };
        let sparkline_days = if sparkline.len() >= 2 { Some(7) } else { None };
        let volume_currency = if dto.core.primary.is_empty() {
            None
        } else {
            Some(dto.core.primary.clone())
        };

        entries.push(EconomyEntry {
            name,
            base_type: None,
            category,
            source: EconomySource::PoeNinja,
            chaos_value: line.primary_value * chaos_rate,
            exalted_value: line.primary_value * ex_rate,
            divine_value: line.primary_value * div_rate,
            sparkline,
            sparkline_days,
            change_pct,
            volume: line.volume_primary_value.filter(|v| v.is_finite()),
            volume_currency,
            details_url,
            icon_url,
        });
    }

    Ok((entries, rates))
}

#[derive(Deserialize)]
struct ScoutLeagueDto {
    #[serde(rename = "Value")]
    value: String,
    #[serde(rename = "DivinePrice")]
    divine_price: Option<f64>,
    #[serde(rename = "ChaosDivinePrice")]
    chaos_divine_price: Option<f64>,
}

#[derive(Deserialize)]
struct ScoutUniquesDto {
    #[serde(rename = "Items", default)]
    items: Vec<ScoutUniqueItemDto>,
}

#[derive(Deserialize)]
struct ScoutUniqueItemDto {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Type", default)]
    base_type: Option<String>,
    #[serde(rename = "CurrentPrice")]
    current_price: Option<f64>,
    #[serde(rename = "CurrentQuantity")]
    current_quantity: Option<f64>,
    #[serde(rename = "IconUrl", default)]
    icon_url: Option<String>,
    #[serde(rename = "PriceLogs", default)]
    price_logs: Vec<Option<ScoutPriceLogDto>>,
}

#[derive(Deserialize)]
struct ScoutPriceLogDto {
    #[serde(rename = "Price")]
    price: Option<f64>,
}

/// Parses a `poe2scout` uniques-by-category JSON payload into normalized entries.
///
/// # Errors
/// Returns [`TradeError::ApiError`] if the JSON payload is invalid.
pub fn parse_scout_uniques(
    body: &str,
    category_slug: &str,
    divine_to_exalted: f64,
    divine_to_chaos: f64,
) -> Result<Vec<EconomyEntry>, TradeError> {
    let dto: ScoutUniquesDto = serde_json::from_str(body).map_err(|err| TradeError::ApiError {
        status: 200,
        code: None,
        message: format!("invalid poe2scout uniques JSON: {err}"),
    })?;

    let mut entries = Vec::with_capacity(dto.items.len());
    for item in dto.items {
        let Some(ex_val) = item.current_price.filter(|v| v.is_finite() && *v > 0.0) else {
            continue;
        };
        let div_val = if divine_to_exalted > 0.0 {
            ex_val / divine_to_exalted
        } else {
            0.0
        };
        let chaos_val = div_val * divine_to_chaos;

        // PriceLogs arrive newest-first and may include null gaps.
        let mut sparkline: Vec<f64> = item
            .price_logs
            .into_iter()
            .flatten()
            .filter_map(|log| log.price)
            .filter(|v| v.is_finite() && *v > 0.0)
            .take(7)
            .collect();
        sparkline.reverse();
        let sparkline_days = u16::try_from(sparkline.len()).ok().filter(|&n| n >= 2);
        let change_pct = match (sparkline.first().copied(), sparkline.last().copied()) {
            (Some(first), Some(last)) if sparkline.len() >= 2 && first > 0.0 => {
                Some(((last - first) / first) * 100.0)
            }
            _ => None,
        };

        entries.push(EconomyEntry {
            name: item.name,
            base_type: item.base_type.filter(|b| !b.trim().is_empty()),
            category: format!("Unique {category_slug}"),
            source: EconomySource::Poe2Scout,
            chaos_value: chaos_val,
            exalted_value: ex_val,
            divine_value: div_val,
            sparkline,
            sparkline_days,
            change_pct,
            volume: item.current_quantity.filter(|v| v.is_finite()),
            volume_currency: None,
            details_url: None,
            icon_url: item
                .icon_url
                .as_deref()
                .and_then(crate::icons::normalize_icon_url),
        });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_poe_ninja_exchange_with_divine_and_exalted_primary() {
        let conquerors = r#"{
            "core": {
                "primary": "divine",
                "rates": { "exalted": 322.2, "chaos": 24.18 }
            },
            "lines": [
                {
                    "id": "fracturing-orb",
                    "primaryValue": 1.67,
                    "volumePrimaryValue": 4972.0,
                    "sparkline": { "totalChange": 8.96, "data": [67.98, null, 30.88, 8.96] }
                }
            ],
            "items": [
                { "id": "fracturing-orb", "name": "Fracturing Orb", "category": "Currency", "detailsId": "fracturing-orb" }
            ]
        }"#;
        let (entries, rates) =
            parse_ninja_exchange_overview(conquerors, "Currency", "conquerors-of-wraeclast")
                .unwrap();
        assert_eq!(entries.len(), 1);
        assert!((rates.divine_to_exalted - 322.2).abs() < 1e-6);
        assert!((rates.divine_to_chaos - 24.18).abs() < 1e-6);
        let e = &entries[0];
        assert_eq!(e.name, "Fracturing Orb");
        assert!((e.divine_value - 1.67).abs() < 1e-6);
        assert!((e.chaos_value - (1.67 * 24.18)).abs() < 1e-4);
        assert!((e.exalted_value - (1.67 * 322.2)).abs() < 1e-4);
        assert_eq!(e.sparkline, vec![67.98, 30.88, 8.96]);
        assert_eq!(e.sparkline_days, Some(7));
        assert_eq!(e.volume_currency.as_deref(), Some("divine"));
        assert_eq!(e.change_pct, Some(8.96));
        assert_eq!(
            e.details_url.as_deref(),
            Some("https://poe.ninja/poe2/economy/conquerors-of-wraeclast/fracturing-orb")
        );

        let standard = r#"{
            "core": {
                "primary": "exalted",
                "rates": { "divine": 0.045, "chaos": 0.8333 }
            },
            "lines": [
                {
                    "id": "divine",
                    "primaryValue": 22.22,
                    "volumePrimaryValue": 33.33,
                    "sparkline": { "totalChange": -5.0, "data": [0.0, -5.0] }
                }
            ],
            "items": [
                { "id": "divine", "name": "Divine Orb", "category": "Currency", "detailsId": "divine-orb" }
            ]
        }"#;
        let (std_entries, std_rates) =
            parse_ninja_exchange_overview(standard, "Currency", "standard").unwrap();
        assert!((std_rates.divine_to_exalted - (1.0 / 0.045)).abs() < 1e-4);
        assert!((std_rates.divine_to_chaos - (0.8333 / 0.045)).abs() < 1e-4);
        assert!((std_entries[0].exalted_value - 22.22).abs() < 1e-4);
        assert!((std_entries[0].divine_value - (22.22 * 0.045)).abs() < 1e-4);
    }

    #[test]
    fn parses_poe2scout_uniques_reverses_sparkline_and_disambiguates_base_type() {
        let body = r#"{
            "Items": [
                {
                    "Name": "Temporalis",
                    "Type": "Silk Robe",
                    "CurrentPrice": 3700.0,
                    "CurrentQuantity": 12.0,
                    "PriceLogs": [
                        null,
                        { "Price": 3700.0 },
                        { "Price": 2500.0 },
                        { "Price": 1850.0 }
                    ]
                },
                {
                    "Name": "Prism Guardian",
                    "Type": "Archon Kite Shield",
                    "CurrentPrice": 100.0,
                    "PriceLogs": []
                },
                {
                    "Name": "Prism Guardian",
                    "Type": "Spirit Shield",
                    "CurrentPrice": 200.0,
                    "PriceLogs": []
                }
            ]
        }"#;
        let entries = parse_scout_uniques(body, "armour", 370.0, 26.0).unwrap();
        assert_eq!(entries.len(), 3);
        let temp = &entries[0];
        assert!((temp.divine_value - 10.0).abs() < 1e-6);
        assert!((temp.chaos_value - 260.0).abs() < 1e-6);
        assert_eq!(temp.sparkline, vec![1850.0, 2500.0, 3700.0]);
        assert_eq!(temp.sparkline_days, Some(3));
        assert_eq!(temp.volume_currency, None);
        assert!((temp.change_pct.unwrap() - 100.0).abs() < 1e-6);

        let snap = EconomySnapshot {
            league: "Conquerors of Wraeclast".into(),
            updated_at_unix: 1000,
            divine_to_exalted: 370.0,
            divine_to_chaos: 26.0,
            ninja_count: 0,
            scout_count: 3,
            entries,
        };
        let picked = snap
            .lookup("prism guardian", Some("Spirit Shield"))
            .unwrap();
        assert!((picked.exalted_value - 200.0).abs() < 1e-6);
        let fallback = snap.lookup("temporalis", Some("Other Base")).unwrap();
        assert_eq!(fallback.base_type.as_deref(), Some("Silk Robe"));
    }

    #[test]
    fn cache_round_trip_staleness_and_age_formatting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("economy_test.json");
        let snap = EconomySnapshot {
            league: "Conquerors of Wraeclast".into(),
            updated_at_unix: 10_000,
            divine_to_exalted: 322.2,
            divine_to_chaos: 24.2,
            ninja_count: 1,
            scout_count: 0,
            entries: vec![EconomyEntry {
                name: "Divine Orb".into(),
                base_type: None,
                category: "Currency".into(),
                source: EconomySource::PoeNinja,
                chaos_value: 24.2,
                exalted_value: 322.2,
                divine_value: 1.0,
                sparkline: vec![1.0, 2.0, 3.0],
                sparkline_days: Some(7),
                change_pct: Some(12.5),
                volume: Some(1000.0),
                volume_currency: Some("divine".into()),
                details_url: None,
                icon_url: Some("https://assets.poe.ninja/poe2/items/stackablecurrency/currencyaddmodtorare.webp".into()),
            }],
        };

        EconomyCacheStore::save_to_path(&path, &snap).unwrap();
        let loaded = EconomyCacheStore::load_from_path(&path).unwrap().unwrap();
        assert_eq!(loaded, snap);

        assert!(!snap.is_stale(11_000, DEFAULT_ECONOMY_TTL_SECS));
        assert!(!snap.is_stale(96_399, DEFAULT_ECONOMY_TTL_SECS));
        assert!(snap.is_stale(96_400, DEFAULT_ECONOMY_TTL_SECS));
        assert!(snap.is_stale(10_300, STARTUP_ECONOMY_MIN_AGE_SECS));
        assert_eq!(EconomySnapshot::format_age(10_000, 10_020), "just now");
        assert_eq!(EconomySnapshot::format_age(10_000, 10_300), "5 min ago");
        assert_eq!(EconomySnapshot::format_age(10_000, 17_200), "2 h ago");
        assert_eq!(EconomySnapshot::format_age(10_000, 182_800), "2 d ago");
        assert_eq!(league_cache_slug("../Weird League!!"), "weird_league");
    }

    #[test]
    fn stats_cache_round_trip_and_staleness() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trade2_stats.json");
        let payload = r#"{"result":[{"id":"explicit","entries":[]}]}"#;
        assert!(StatsCacheStore::load_from_path(&path).unwrap().is_none());
        StatsCacheStore::save_to_path(&path, payload).unwrap();
        let (loaded, mtime) = StatsCacheStore::load_from_path(&path).unwrap().unwrap();
        assert_eq!(loaded, payload);
        assert!(mtime > 0);
        assert!(!StatsCacheStore::is_stale(
            10_000,
            10_500,
            DEFAULT_ECONOMY_TTL_SECS
        ));
        assert!(StatsCacheStore::is_stale(
            10_000,
            96_400,
            DEFAULT_ECONOMY_TTL_SECS
        ));
    }

    #[test]
    fn resolves_cache_dir_precedence_on_windows_and_unix() {
        use std::ffi::OsStr;

        assert_eq!(
            resolve_cache_dir(
                Some(OsStr::new("C:\\Local")),
                Some(OsStr::new("C:\\Roaming")),
                Some(OsStr::new("C:\\Users\\player")),
                None,
                None,
                true,
            ),
            Some(
                PathBuf::from("C:\\Local")
                    .join("bargain_poe2")
                    .join("cache")
            )
        );
        assert_eq!(
            resolve_cache_dir(
                Some(OsStr::new("")),
                Some(OsStr::new("C:\\Roaming")),
                Some(OsStr::new("C:\\Users\\player")),
                None,
                None,
                true,
            ),
            Some(
                PathBuf::from("C:\\Roaming")
                    .join("bargain_poe2")
                    .join("cache")
            )
        );
        assert_eq!(
            resolve_cache_dir(
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("C:\\Users\\player")),
                None,
                None,
                true,
            ),
            Some(
                PathBuf::from("C:\\Users\\player")
                    .join(".cache")
                    .join("bargain_poe2")
            )
        );
        assert_eq!(resolve_cache_dir(None, None, None, None, None, true), None);

        assert_eq!(
            resolve_cache_dir(
                None,
                None,
                None,
                Some(OsStr::new("/tmp/xdg-cache")),
                Some(OsStr::new("/home/player")),
                false,
            ),
            Some(PathBuf::from("/tmp/xdg-cache").join("bargain_poe2"))
        );
        assert_eq!(
            resolve_cache_dir(
                None,
                None,
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("/home/player")),
                false,
            ),
            Some(
                PathBuf::from("/home/player")
                    .join(".cache")
                    .join("bargain_poe2")
            )
        );
        assert_eq!(resolve_cache_dir(None, None, None, None, None, false), None);
        assert!(EconomyCacheStore::cache_dir().is_some());
    }
}
