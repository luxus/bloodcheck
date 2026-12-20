//! Interactive visible Chromium mini-auth helper for capturing `pathofexile.com` session cookies.
//!
//! This helper opens a normal visible browser window for the **user** to sign in and complete any
//! Cloudflare check themselves. It never injects scripts, clicks elements, or automates checks.

use std::env;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cdp::{CdpClient, parse_devtools_active_port};
use crate::error::PlatformError;

const BROWSER_CANDIDATES: &[&str] = &[
    "google-chrome-stable",
    "google-chrome",
    "chromium",
    "chromium-browser",
    "brave",
    "brave-browser",
    "vivaldi",
    "vivaldi-stable",
    "microsoft-edge",
];
const ACTIVE_PORT_TIMEOUT: Duration = Duration::from_secs(15);
const POLL_INTERVAL: Duration = Duration::from_millis(900);

/// Configuration for an interactive visible auth-browser session.
#[derive(Clone, Debug)]
pub struct AuthBrowserConfig {
    pub league: String,
    pub timeout: Duration,
    pub require_poesessid: bool,
    pub previous_cf_clearance: Option<String>,
}

impl Default for AuthBrowserConfig {
    fn default() -> Self {
        Self {
            league: "Standard".to_owned(),
            timeout: Duration::from_secs(300),
            require_poesessid: false,
            previous_cf_clearance: None,
        }
    }
}

/// Captured browser credentials (cookies redacted in `Debug` output).
#[derive(Clone, PartialEq, Eq)]
pub struct AuthBrowserOutcome {
    pub poesessid: Option<String>,
    pub cf_clearance: Option<String>,
    pub user_agent: String,
}

impl fmt::Debug for AuthBrowserOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthBrowserOutcome")
            .field("poesessid", &self.poesessid.as_ref().map(|_| "<redacted>"))
            .field(
                "cf_clearance",
                &self.cf_clearance.as_ref().map(|_| "<redacted>"),
            )
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Locates a Chromium-family browser binary via `BARGAIN_AUTH_BROWSER` or `PATH`.
#[must_use]
pub fn discover_chromium_browser() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("BARGAIN_AUTH_BROWSER") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }

    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for candidate in BROWSER_CANDIDATES {
            let full = dir.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// Resolves the dedicated `0700` browser profile directory for `bargain_poe2` auth.
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if neither `XDG_STATE_HOME` nor `HOME` is set.
pub fn default_auth_profile_dir() -> Result<PathBuf, PlatformError> {
    if let Some(state) = env::var_os("XDG_STATE_HOME") {
        return Ok(PathBuf::from(state)
            .join("bargain_poe2")
            .join("auth-profile"));
    }
    if let Some(home) = env::var_os("HOME") {
        return Ok(PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("bargain_poe2")
            .join("auth-profile"));
    }
    Err(PlatformError::SettingsIo(
        "neither XDG_STATE_HOME nor HOME is set".into(),
    ))
}

/// Launches a visible Chromium `--app` window for user sign-in and reads `pathofexile.com` cookies via loopback CDP.
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if no browser is found, CDP fails, the browser is closed
/// before cookies are captured, or the timeout expires.
pub fn run_auth_browser_session(
    config: &AuthBrowserConfig,
) -> Result<AuthBrowserOutcome, PlatformError> {
    let browser = discover_chromium_browser().ok_or_else(|| {
        PlatformError::SettingsIo(
            "no Chromium/Chrome browser found in PATH; set BARGAIN_AUTH_BROWSER or enter cookies manually"
                .into(),
        )
    })?;

    let profile_dir = default_auth_profile_dir()?;
    fs::create_dir_all(&profile_dir).map_err(|err| {
        PlatformError::SettingsIo(format!("mkdir {}: {err}", profile_dir.display()))
    })?;
    fs::set_permissions(&profile_dir, fs::Permissions::from_mode(0o700)).map_err(|err| {
        PlatformError::SettingsIo(format!("chmod {}: {err}", profile_dir.display()))
    })?;

    let active_port_path = profile_dir.join("DevToolsActivePort");
    let _ = fs::remove_file(&active_port_path);

    let encoded_league = encode_segment(&config.league);
    let url = format!("https://www.pathofexile.com/trade2/search/poe2/{encoded_league}");

    let child = Command::new(&browser)
        .arg(format!("--app={url}"))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg("--remote-debugging-port=0")
        .arg("--window-size=980,760")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| PlatformError::SettingsIo(format!("spawn {}: {err}", browser.display())))?;
    let mut guard = ChildGuard(child);

    let (port, ws_path) = wait_for_active_port(&active_port_path, &mut guard.0)?;
    let mut cdp = CdpClient::connect_loopback(port, &ws_path, Duration::from_secs(5))?;

    let version = cdp.call("Browser.getVersion", &json!({}))?;
    let user_agent = version
        .get("userAgent")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Mozilla/5.0")
        .to_owned();

    let started = Instant::now();
    let deadline = started + config.timeout;
    let mut last_sess: Option<String> = None;
    let mut last_cf: Option<String> = None;
    let mut ready_streak: u8 = 0;

    while Instant::now() < deadline {
        if let Ok(Some(_)) = guard.0.try_wait() {
            if last_sess.is_some() || last_cf.is_some() {
                return Ok(AuthBrowserOutcome {
                    poesessid: last_sess,
                    cf_clearance: last_cf,
                    user_agent,
                });
            }
            return Err(PlatformError::SettingsIo(
                "auth browser closed before pathofexile.com session cookies were captured".into(),
            ));
        }

        if let Ok(cookie_res) = cdp.call("Storage.getCookies", &json!({})) {
            let (sess, cf) = extract_poe_cookies(&cookie_res);
            if sess.is_some() {
                last_sess = sess;
            }
            if cf.is_some() {
                last_cf = cf;
            }
        }

        let page_ready = cdp
            .call("Target.getTargets", &json!({}))
            .is_ok_and(|targets| is_trade_page_ready(&targets));

        let has_sess = last_sess.is_some() || !config.require_poesessid;
        let cf_fresh = last_cf.is_some() && last_cf != config.previous_cf_clearance;
        let enough_elapsed =
            config.previous_cf_clearance.is_none() || started.elapsed() >= Duration::from_secs(3);

        if page_ready && (has_sess && (cf_fresh || (last_sess.is_some() && enough_elapsed))) {
            ready_streak = ready_streak.saturating_add(1);
            if ready_streak >= 2 {
                return Ok(AuthBrowserOutcome {
                    poesessid: last_sess,
                    cf_clearance: last_cf,
                    user_agent,
                });
            }
        } else {
            ready_streak = 0;
        }

        thread::sleep(POLL_INTERVAL);
    }

    if last_sess.is_some() || last_cf.is_some() {
        return Ok(AuthBrowserOutcome {
            poesessid: last_sess,
            cf_clearance: last_cf,
            user_agent,
        });
    }

    Err(PlatformError::SettingsIo(
        "auth browser timed out waiting for pathofexile.com sign-in".into(),
    ))
}

fn wait_for_active_port(path: &Path, child: &mut Child) -> Result<(u16, String), PlatformError> {
    let deadline = Instant::now() + ACTIVE_PORT_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(PlatformError::SettingsIo(format!(
                "auth browser exited early ({status}) before exposing DevToolsActivePort"
            )));
        }
        if let Ok(raw) = fs::read_to_string(path)
            && let Ok(parsed) = parse_devtools_active_port(&raw)
        {
            return Ok(parsed);
        }
        thread::sleep(Duration::from_millis(200));
    }
    Err(PlatformError::SettingsIo(
        "timed out waiting for Chromium DevToolsActivePort".into(),
    ))
}

/// Extracts `POESESSID` and `cf_clearance` cookies scoped to `pathofexile.com` domains.
#[must_use]
pub fn extract_poe_cookies(cdp_result: &Value) -> (Option<String>, Option<String>) {
    let mut poesessid = None;
    let mut cf_clearance = None;

    let Some(cookies) = cdp_result.get("cookies").and_then(Value::as_array) else {
        return (None, None);
    };

    for cookie in cookies {
        let Some(domain) = cookie.get("domain").and_then(Value::as_str) else {
            continue;
        };
        let normalized = domain.trim().trim_start_matches('.').to_ascii_lowercase();
        if normalized != "pathofexile.com" && !normalized.ends_with(".pathofexile.com") {
            continue;
        }
        let Some(name) = cookie.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(value) = cookie.get("value").and_then(Value::as_str) else {
            continue;
        };
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.contains(['\r', '\n', '\0']) {
            continue;
        }
        match name {
            "POESESSID" => poesessid = Some(trimmed.to_owned()),
            "cf_clearance" => cf_clearance = Some(trimmed.to_owned()),
            _ => {}
        }
    }

    (poesessid, cf_clearance)
}

/// Returns `true` when a visible `pathofexile.com/trade2` page target has moved past Cloudflare.
#[must_use]
pub fn is_trade_page_ready(targets_result: &Value) -> bool {
    let Some(targets) = targets_result.get("targetInfos").and_then(Value::as_array) else {
        return false;
    };
    targets.iter().any(|target| {
        let is_page = target.get("type").and_then(Value::as_str) == Some("page");
        let url_ok = target
            .get("url")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("https://www.pathofexile.com/trade2"));
        let title_ok = target
            .get("title")
            .and_then(Value::as_str)
            .is_some_and(|t| {
                let trimmed = t.trim();
                let lower = trimmed.to_ascii_lowercase();
                !trimmed.is_empty()
                    && !lower.contains("just a moment")
                    && !lower.contains("attention required")
            });
        is_page && url_ok && title_ok
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_only_poe_domain_cookies_and_redacts_debug() {
        let payload = json!({
            "cookies": [
                {"name": "POESESSID", "value": "evil_sess", "domain": "notpathofexile.com"},
                {"name": "POESESSID", "value": "real_sess", "domain": ".pathofexile.com"},
                {"name": "cf_clearance", "value": "real_cf", "domain": "www.pathofexile.com"},
                {"name": "cf_clearance", "value": "bad\nval", "domain": "www.pathofexile.com"}
            ]
        });
        let (sess, cf) = extract_poe_cookies(&payload);
        assert_eq!(sess.as_deref(), Some("real_sess"));
        assert_eq!(cf.as_deref(), Some("real_cf"));

        let outcome = AuthBrowserOutcome {
            poesessid: sess,
            cf_clearance: cf,
            user_agent: "Chrome/159".into(),
        };
        let dbg = format!("{outcome:?}");
        assert!(!dbg.contains("real_sess"));
        assert!(!dbg.contains("real_cf"));
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn detects_ready_trade2_page_past_cloudflare_challenge() {
        let challenge = json!({
            "targetInfos": [
                {"type": "page", "url": "https://www.pathofexile.com/trade2/search/poe2/Standard", "title": "Just a moment..."}
            ]
        });
        assert!(!is_trade_page_ready(&challenge));

        let ready = json!({
            "targetInfos": [
                {"type": "page", "url": "https://www.pathofexile.com/trade2/search/poe2/Standard", "title": "Path of Exile 2 Trade"}
            ]
        });
        assert!(is_trade_page_ready(&ready));
    }
}
