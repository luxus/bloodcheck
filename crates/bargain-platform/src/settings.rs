//! Persistent XDG user settings store with `0700`/`0600` modes and atomic writes.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::PlatformError;
use crate::platform_fs::{
    create_private_temp, default_config_dir, open_read_nofollow, set_private_dir_mode,
    set_private_file_mode,
};

const MAX_SETTINGS_BYTES: u64 = 64 * 1024;
const MAX_MACRO_ENTRIES: usize = 32;
const MAX_MACRO_ID_LEN: usize = 48;

/// User-configured in-game chat command bound to an optional global shortcut.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCommand {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub hotkey: Option<String>,
    #[serde(default = "default_true")]
    pub submit: bool,
}

/// User-configured regex string with one-click copy, optional shortcut, and optional auto-paste.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegexHotkey {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub pattern: String,
    #[serde(default)]
    pub hotkey: Option<String>,
    #[serde(default)]
    pub paste: bool,
}

/// Default PoE 2 chat commands modeled after Sidekick's built-in presets.
#[must_use]
pub fn default_chat_commands() -> Vec<ChatCommand> {
    vec![
        ChatCommand {
            id: "hideout".to_owned(),
            command: "/hideout".to_owned(),
            hotkey: Some("f5".to_owned()),
            submit: true,
        },
        ChatCommand {
            id: "leave".to_owned(),
            command: "/leave".to_owned(),
            hotkey: Some("f4".to_owned()),
            submit: true,
        },
        ChatCommand {
            id: "exit".to_owned(),
            command: "/exit".to_owned(),
            hotkey: None,
            submit: true,
        },
        ChatCommand {
            id: "invite_last".to_owned(),
            command: "/invite @last".to_owned(),
            hotkey: None,
            submit: true,
        },
        ChatCommand {
            id: "kick_last".to_owned(),
            command: "/kick @last".to_owned(),
            hotkey: None,
            submit: true,
        },
        ChatCommand {
            id: "last_whisper".to_owned(),
            command: "@last".to_owned(),
            hotkey: None,
            submit: false,
        },
    ]
}

/// User preferences persisted in `$XDG_CONFIG_HOME/bargain_poe2/settings.json`.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent orthogonal user preference toggles persisted in settings.json"
)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_league")]
    pub league: String,
    #[serde(default = "default_hotkey_hold", alias = "hotkey")]
    pub hotkey_hold: Option<String>,
    #[serde(default = "default_hotkey_locked")]
    pub hotkey_locked: Option<String>,
    #[serde(default = "default_hotkey_settings")]
    pub hotkey_settings: Option<String>,
    #[serde(default = "default_hotkey_item_search")]
    pub hotkey_item_search: Option<String>,
    #[serde(default = "default_hotkey_backend")]
    pub hotkey_backend: String,
    #[serde(default)]
    pub client_txt_path: Option<String>,
    #[serde(default = "default_true")]
    pub restore_clipboard: bool,
    #[serde(default = "default_min_roll_tolerance")]
    pub min_roll_tolerance: f64,
    #[serde(default = "default_max_fetch_listings")]
    pub max_fetch_listings: usize,
    #[serde(default = "default_listing_status")]
    pub listing_status: String,
    #[serde(default = "default_auto_search_mode")]
    pub auto_search_mode: String,
    #[serde(default = "default_auto_search_delay_ms")]
    pub auto_search_delay_ms: u64,
    #[serde(default = "default_stat_fill_mode")]
    pub stat_fill_mode: String,
    #[serde(default = "default_stat_fill_percent")]
    pub stat_fill_percent: u32,
    #[serde(default = "default_primary_currency")]
    pub primary_currency: String,
    #[serde(default = "default_preselect_mode")]
    pub preselect_mode: String,
    #[serde(default)]
    pub always_select_mods: String,
    #[serde(default)]
    pub always_ignore_mods: String,
    #[serde(default = "default_true")]
    pub show_wiki_link: bool,
    #[serde(default = "default_true")]
    pub show_poe2db_link: bool,
    #[serde(default = "default_true")]
    pub show_coe_link: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub dark_mode: bool,
    #[serde(default)]
    pub setup_dismissed: bool,
    #[serde(default = "default_chat_commands")]
    pub chat_commands: Vec<ChatCommand>,
    #[serde(default)]
    pub regex_hotkeys: Vec<RegexHotkey>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            league: default_league(),
            hotkey_hold: default_hotkey_hold(),
            hotkey_locked: default_hotkey_locked(),
            hotkey_settings: default_hotkey_settings(),
            hotkey_item_search: default_hotkey_item_search(),
            hotkey_backend: default_hotkey_backend(),
            client_txt_path: None,
            restore_clipboard: default_true(),
            min_roll_tolerance: default_min_roll_tolerance(),
            max_fetch_listings: default_max_fetch_listings(),
            listing_status: default_listing_status(),
            auto_search_mode: default_auto_search_mode(),
            auto_search_delay_ms: default_auto_search_delay_ms(),
            stat_fill_mode: default_stat_fill_mode(),
            stat_fill_percent: default_stat_fill_percent(),
            primary_currency: default_primary_currency(),
            preselect_mode: default_preselect_mode(),
            always_select_mods: String::new(),
            always_ignore_mods: String::new(),
            show_wiki_link: default_true(),
            show_poe2db_link: default_true(),
            show_coe_link: default_true(),
            auto_check_updates: default_true(),
            theme: default_theme(),
            dark_mode: default_true(),
            setup_dismissed: false,
            chat_commands: default_chat_commands(),
            regex_hotkeys: Vec::new(),
        }
    }
}

impl AppSettings {
    /// Normalizes user-supplied values to safe, valid bounds.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        let league = self.league.trim();
        self.league = if league.is_empty() {
            default_league()
        } else {
            league.to_owned()
        };

        self.hotkey_hold = sanitize_optional_hotkey(self.hotkey_hold);
        self.hotkey_locked = sanitize_optional_hotkey(self.hotkey_locked);
        self.hotkey_settings = sanitize_optional_hotkey(self.hotkey_settings);
        self.hotkey_item_search = sanitize_optional_hotkey(self.hotkey_item_search);
        self.hotkey_backend = normalize_hotkey_backend(&self.hotkey_backend).to_owned();

        self.client_txt_path = self.client_txt_path.and_then(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        });

        self.min_roll_tolerance = if self.min_roll_tolerance.is_finite() {
            self.min_roll_tolerance.clamp(0.5, 1.0)
        } else {
            default_min_roll_tolerance()
        };

        self.max_fetch_listings = self.max_fetch_listings.clamp(5, 40);
        self.listing_status = normalize_listing_status(&self.listing_status).to_owned();
        self.auto_search_mode = normalize_auto_search_mode(&self.auto_search_mode).to_owned();
        self.auto_search_delay_ms = self.auto_search_delay_ms.clamp(100, 3000);
        self.stat_fill_mode = normalize_stat_fill_mode(&self.stat_fill_mode).to_owned();
        self.stat_fill_percent = self.stat_fill_percent.clamp(0, 50);
        self.primary_currency = normalize_primary_currency(&self.primary_currency).to_owned();
        self.preselect_mode = normalize_preselect_mode(&self.preselect_mode).to_owned();
        self.always_select_mods = sanitize_csv_keywords(&self.always_select_mods);
        self.always_ignore_mods = sanitize_csv_keywords(&self.always_ignore_mods);
        self.theme = normalize_theme(&self.theme);
        self.min_roll_tolerance = self.effective_min_tolerance();
        self.chat_commands = sanitize_chat_commands(self.chat_commands);
        self.regex_hotkeys = sanitize_regex_hotkeys(self.regex_hotkeys);
        self
    }

    /// Computes the effective minimum roll multiplier from `stat_fill_mode` and `stat_fill_percent`.
    #[must_use]
    pub fn effective_min_tolerance(&self) -> f64 {
        if normalize_stat_fill_mode(&self.stat_fill_mode) == "exact" {
            1.0
        } else {
            (1.0 - f64::from(self.stat_fill_percent.clamp(0, 50)) / 100.0).clamp(0.5, 1.0)
        }
    }
}

/// Validates a `trade2` status option, falling back to `"securable"` (Instant Buyout).
#[must_use]
pub fn normalize_listing_status(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "available" => "available",
        "online" => "online",
        "any" => "any",
        _ => "securable",
    }
}

/// Validates a global shortcut backend mode, falling back to `"auto"`.
#[must_use]
pub fn normalize_hotkey_backend(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "portal" => "portal",
        "manual" => "manual",
        _ => "auto",
    }
}

fn sanitize_csv_keywords(raw: &str) -> String {
    raw.replace(['\r', '\n', '\0'], "")
        .trim()
        .chars()
        .take(512)
        .collect()
}

fn sanitize_optional_hotkey(raw: Option<String>) -> Option<String> {
    raw.and_then(|value| {
        let trimmed = value.trim().to_ascii_lowercase();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

/// Validates a macro entry identifier (`[a-zA-Z0-9_-]`, 1..=48 bytes) for safe IPC/bind dispatch.
#[must_use]
pub fn is_valid_macro_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_MACRO_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn make_unique_macro_id(raw: &str, prefix: &str, seq: usize, used: &mut Vec<String>) -> String {
    let cleaned: String = raw
        .trim()
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric() || *b == b'_' || *b == b'-')
        .take(MAX_MACRO_ID_LEN)
        .map(char::from)
        .collect();
    let base = if cleaned.is_empty() {
        format!("{prefix}_{seq}")
    } else {
        cleaned
    };
    let mut candidate = base.clone();
    let mut suffix = 2usize;
    while used.iter().any(|existing| existing == &candidate) {
        let tail = format!("_{suffix}");
        let keep = MAX_MACRO_ID_LEN.saturating_sub(tail.len());
        let head: String = base.chars().take(keep).collect();
        candidate = format!("{head}{tail}");
        suffix += 1;
    }
    used.push(candidate.clone());
    candidate
}

fn sanitize_chat_commands(entries: Vec<ChatCommand>) -> Vec<ChatCommand> {
    let mut used = Vec::with_capacity(entries.len().min(MAX_MACRO_ENTRIES));
    let mut out = Vec::with_capacity(entries.len().min(MAX_MACRO_ENTRIES));
    for (idx, entry) in entries.into_iter().take(MAX_MACRO_ENTRIES).enumerate() {
        let id = make_unique_macro_id(&entry.id, "cmd", idx + 1, &mut used);
        let command = entry.command.replace(['\r', '\n', '\0'], "");
        let command = command.trim().to_owned();
        let hotkey = sanitize_optional_hotkey(entry.hotkey);
        out.push(ChatCommand {
            id,
            command,
            hotkey,
            submit: entry.submit,
        });
    }
    out
}

fn sanitize_regex_hotkeys(entries: Vec<RegexHotkey>) -> Vec<RegexHotkey> {
    let mut used = Vec::with_capacity(entries.len().min(MAX_MACRO_ENTRIES));
    let mut out = Vec::with_capacity(entries.len().min(MAX_MACRO_ENTRIES));
    for (idx, entry) in entries.into_iter().take(MAX_MACRO_ENTRIES).enumerate() {
        let id = make_unique_macro_id(&entry.id, "rx", idx + 1, &mut used);
        let label = entry.label.replace(['\r', '\n', '\0'], "");
        let label = label.trim().to_owned();
        let pattern = entry.pattern.replace(['\r', '\n', '\0'], "");
        let pattern = pattern.trim().to_owned();
        let hotkey = sanitize_optional_hotkey(entry.hotkey);
        out.push(RegexHotkey {
            id,
            label,
            pattern,
            hotkey,
            paste: entry.paste,
        });
    }
    out
}

fn default_league() -> String {
    "Standard".to_owned()
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "serde default fn for Option<String> must return Option<String>"
)]
fn default_hotkey_hold() -> Option<String> {
    Some("ctrl+d".to_owned())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "serde default fn for Option<String> must return Option<String>"
)]
fn default_hotkey_locked() -> Option<String> {
    Some("ctrl+alt+d".to_owned())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "serde default fn for Option<String> must return Option<String>"
)]
fn default_hotkey_settings() -> Option<String> {
    Some("ctrl+alt+s".to_owned())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "serde default fn for Option<String> must return Option<String>"
)]
fn default_hotkey_item_search() -> Option<String> {
    Some("ctrl+space".to_owned())
}

fn default_hotkey_backend() -> String {
    "auto".to_owned()
}

const fn default_true() -> bool {
    true
}

const fn default_min_roll_tolerance() -> f64 {
    0.9
}

const fn default_max_fetch_listings() -> usize {
    20
}

/// Validates an auto-search trigger mode, falling back to `"delay"`.
#[must_use]
pub fn normalize_auto_search_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "instant" => "instant",
        "manual" => "manual",
        _ => "delay",
    }
}

/// Validates a stat value pre-fill mode, falling back to `"percent"`.
#[must_use]
pub fn normalize_stat_fill_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "exact" => "exact",
        _ => "percent",
    }
}

/// Validates the preferred primary base currency, falling back to `"exalted"`.
#[must_use]
pub fn normalize_primary_currency(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "chaos" => "chaos",
        _ => "exalted",
    }
}

/// Validates the modifier pre-selection mode, falling back to `"smart"`.
#[must_use]
pub fn normalize_preselect_mode(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" => "all",
        "none" => "none",
        _ => "smart",
    }
}

fn default_listing_status() -> String {
    "securable".to_owned()
}

fn default_auto_search_mode() -> String {
    "delay".to_owned()
}

const fn default_auto_search_delay_ms() -> u64 {
    500
}

fn default_stat_fill_mode() -> String {
    "percent".to_owned()
}

const fn default_stat_fill_percent() -> u32 {
    10
}

fn default_primary_currency() -> String {
    "exalted".to_owned()
}

fn default_preselect_mode() -> String {
    "smart".to_owned()
}

fn default_theme() -> String {
    "oc-2".to_owned()
}

/// Normalizes a color theme identifier, falling back to `"oc-2"` (`OpenCode` default).
#[must_use]
pub fn normalize_theme(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        default_theme()
    } else {
        trimmed
    }
}

/// XDG-config-backed settings store enforcing `0700` directory and `0600` file modes.
pub struct SettingsStore;

impl SettingsStore {
    /// Resolves the platform config directory path for `settings.json`.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] if no suitable environment variable is set.
    pub fn default_path() -> Result<PathBuf, PlatformError> {
        Ok(default_config_dir()?.join("settings.json"))
    }

    /// Loads settings from `path`, refusing symlinks, special files, and oversized payloads.
    ///
    /// Returns `Ok(None)` when the file does not exist.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] on symlink, non-regular file, size, or JSON errors.
    pub fn load_from(path: &Path) -> Result<Option<AppSettings>, PlatformError> {
        let symlink_meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(PlatformError::SettingsIo(format!(
                    "stat {}: {err}",
                    path.display()
                )));
            }
        };

        if symlink_meta.file_type().is_symlink() {
            return Err(PlatformError::SettingsIo(format!(
                "{} is a symlink (refusing to follow)",
                path.display()
            )));
        }
        if !symlink_meta.is_file() {
            return Err(PlatformError::SettingsIo(format!(
                "{} is not a regular file",
                path.display()
            )));
        }

        let file = open_read_nofollow(path)?;

        let meta = file
            .metadata()
            .map_err(|err| PlatformError::SettingsIo(format!("fstat {}: {err}", path.display())))?;
        if !meta.is_file() {
            return Err(PlatformError::SettingsIo(format!(
                "{} is not a regular file",
                path.display()
            )));
        }

        let mut buf = Vec::new();
        file.take(MAX_SETTINGS_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|err| PlatformError::SettingsIo(format!("read {}: {err}", path.display())))?;
        if buf.len() as u64 > MAX_SETTINGS_BYTES {
            return Err(PlatformError::SettingsIo(format!(
                "settings file exceeded {MAX_SETTINGS_BYTES} bytes"
            )));
        }

        let settings: AppSettings = serde_json::from_slice(&buf)
            .map_err(|err| PlatformError::SettingsIo(format!("parse JSON: {err}")))?;
        Ok(Some(settings.sanitized()))
    }

    /// Writes settings atomically to `path` with `0700` parent directory and `0600` file mode.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] on serialization or filesystem failures.
    pub fn save_to(path: &Path, settings: &AppSettings) -> Result<(), PlatformError> {
        let normalized = settings.clone().sanitized();
        let parent = path
            .parent()
            .ok_or_else(|| PlatformError::SettingsIo("settings path has no parent".into()))?;
        fs::create_dir_all(parent).map_err(|err| {
            PlatformError::SettingsIo(format!("mkdir {}: {err}", parent.display()))
        })?;
        set_private_dir_mode(parent)?;

        let serialized = serde_json::to_vec_pretty(&normalized)
            .map_err(|err| PlatformError::SettingsIo(format!("serialize JSON: {err}")))?;

        let tmp_path = parent.join(format!(".settings.tmp.{}", std::process::id()));
        let mut tmp = create_private_temp(&tmp_path)?;

        let write_result = (|| -> Result<(), PlatformError> {
            tmp.write_all(&serialized)
                .map_err(|err| PlatformError::SettingsIo(format!("write temp: {err}")))?;
            tmp.sync_all()
                .map_err(|err| PlatformError::SettingsIo(format!("sync temp: {err}")))?;
            set_private_file_mode(&tmp_path)?;
            drop(tmp);
            fs::rename(&tmp_path, path)
                .map_err(|err| PlatformError::SettingsIo(format!("rename temp: {err}")))?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result
    }

    /// Loads settings from the default XDG config path.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] on path or file errors.
    pub fn load_default() -> Result<Option<AppSettings>, PlatformError> {
        let path = Self::default_path()?;
        Self::load_from(&path)
    }

    /// Saves settings atomically to the default XDG config path.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] on path or file errors.
    pub fn save_default(settings: &AppSettings) -> Result<(), PlatformError> {
        let path = Self::default_path()?;
        Self::save_to(&path, settings)
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn round_trip_preserves_false_bool_and_sets_private_modes() {
        let dir = tempdir().unwrap();
        let cfg_dir = dir.path().join("bargain_poe2");
        let path = cfg_dir.join("settings.json");

        let input = AppSettings {
            league: "Dawn of the Hunt".into(),
            hotkey_hold: Some("ctrl+d".into()),
            hotkey_locked: Some("ctrl+alt+d".into()),
            hotkey_settings: None,
            hotkey_item_search: Some("ctrl+space".into()),
            hotkey_backend: "portal".into(),
            client_txt_path: Some("/home/player/poe2/logs/Client.txt".into()),
            restore_clipboard: false,
            min_roll_tolerance: 1.0,
            max_fetch_listings: 15,
            listing_status: "available".into(),
            auto_search_mode: "manual".into(),
            auto_search_delay_ms: 1000,
            stat_fill_mode: "exact".into(),
            stat_fill_percent: 15,
            primary_currency: "chaos".into(),
            preselect_mode: "all".into(),
            always_select_mods: "spirit, movement speed".into(),
            always_ignore_mods: "light radius".into(),
            show_wiki_link: false,
            show_poe2db_link: true,
            show_coe_link: false,
            auto_check_updates: false,
            theme: "catppuccin".into(),
            dark_mode: false,
            setup_dismissed: true,
            chat_commands: default_chat_commands(),
            regex_hotkeys: vec![RegexHotkey {
                id: "maps_good".into(),
                label: "Good maps".into(),
                pattern: r"!elem|!no regen".into(),
                hotkey: Some("ctrl+f1".into()),
                paste: true,
            }],
        };

        SettingsStore::save_to(&path, &input).unwrap();
        #[cfg(unix)]
        {
            let dir_mode = fs::metadata(&cfg_dir).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }

        let loaded = SettingsStore::load_from(&path).unwrap().unwrap();
        assert_eq!(loaded, input);
        assert!(!loaded.restore_clipboard);
        assert_eq!(loaded.hotkey_settings, None);
        assert!((loaded.effective_min_tolerance() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn legacy_hotkey_field_migrates_to_hotkey_hold_and_defaults_others() {
        let legacy: AppSettings = serde_json::from_str(r#"{"hotkey": "ALT+F"}"#).unwrap();
        let sanitized = legacy.sanitized();
        assert_eq!(sanitized.hotkey_hold.as_deref(), Some("alt+f"));
        assert_eq!(sanitized.hotkey_locked.as_deref(), Some("ctrl+alt+d"));
        assert_eq!(sanitized.hotkey_settings.as_deref(), Some("ctrl+alt+s"));
        assert_eq!(sanitized.hotkey_backend, "auto");
    }

    #[test]
    fn explicit_null_hotkey_stays_cleared() {
        let parsed: AppSettings = serde_json::from_str(
            r#"{"hotkey_hold": null, "hotkey_locked": "   ", "hotkey_settings": null}"#,
        )
        .unwrap();
        let sanitized = parsed.sanitized();
        assert_eq!(sanitized.hotkey_hold, None);
        assert_eq!(sanitized.hotkey_locked, None);
        assert_eq!(sanitized.hotkey_settings, None);
    }

    #[test]
    fn load_returns_none_when_missing() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("missing.json");
        assert_eq!(SettingsStore::load_from(&path).unwrap(), None);
    }

    #[test]
    fn load_refuses_symlinks_and_oversized_files() {
        let dir = tempdir().unwrap();
        #[cfg(unix)]
        {
            let target = dir.path().join("real.json");
            let link = dir.path().join("link.json");
            fs::write(&target, b"{}").unwrap();
            symlink(&target, &link).unwrap();

            let err = SettingsStore::load_from(&link).unwrap_err();
            assert!(err.to_string().contains("symlink"));
        }

        let big = dir.path().join("big.json");
        let payload = vec![b' '; usize::try_from(MAX_SETTINGS_BYTES).unwrap() + 1];
        fs::write(&big, payload).unwrap();
        let err = SettingsStore::load_from(&big).unwrap_err();
        assert!(err.to_string().contains("exceeded"));
    }

    #[test]
    fn sanitized_clamps_bounds_and_defaults_empty_strings() {
        let out = AppSettings {
            league: "   ".into(),
            hotkey_hold: Some(String::new()),
            hotkey_locked: Some("  CTRL+ALT+D  ".into()),
            hotkey_settings: None,
            hotkey_item_search: Some("  CTRL+SPACE ".into()),
            hotkey_backend: "bogus".into(),
            client_txt_path: Some("  ".into()),
            restore_clipboard: true,
            min_roll_tolerance: f64::NAN,
            max_fetch_listings: 999,
            listing_status: "invalid".into(),
            auto_search_mode: "bogus".into(),
            auto_search_delay_ms: 99_999,
            stat_fill_mode: "invalid".into(),
            stat_fill_percent: 99,
            primary_currency: "invalid".into(),
            preselect_mode: "invalid".into(),
            always_select_mods: "  spirit\r\n, cast speed  ".into(),
            always_ignore_mods: "  thorns\0 ".into(),
            show_wiki_link: true,
            show_poe2db_link: true,
            show_coe_link: true,
            auto_check_updates: true,
            theme: "  BAD THEME! ".into(),
            dark_mode: true,
            setup_dismissed: false,
            chat_commands: vec![
                ChatCommand {
                    id: "bad id!".into(),
                    command: "  /hideout\n".into(),
                    hotkey: Some("  F5 ".into()),
                    submit: true,
                },
                ChatCommand {
                    id: "bad id!".into(),
                    command: "/leave".into(),
                    hotkey: Some("   ".into()),
                    submit: false,
                },
            ],
            regex_hotkeys: vec![RegexHotkey {
                id: String::new(),
                label: "  Maps\r\n".into(),
                pattern: "  !reflect\n".into(),
                hotkey: Some("CTRL+9".into()),
                paste: true,
            }],
        }
        .sanitized();

        assert_eq!(out.league, "Standard");
        assert_eq!(out.hotkey_hold, None);
        assert_eq!(out.hotkey_locked.as_deref(), Some("ctrl+alt+d"));
        assert_eq!(out.hotkey_settings, None);
        assert_eq!(out.hotkey_item_search.as_deref(), Some("ctrl+space"));
        assert_eq!(out.hotkey_backend, "auto");
        assert_eq!(out.client_txt_path, None);
        assert!((out.min_roll_tolerance - 0.5).abs() < f64::EPSILON);
        assert_eq!(out.max_fetch_listings, 40);
        assert_eq!(out.listing_status, "securable");
        assert_eq!(out.auto_search_mode, "delay");
        assert_eq!(out.auto_search_delay_ms, 3000);
        assert_eq!(out.stat_fill_mode, "percent");
        assert_eq!(out.stat_fill_percent, 50);
        assert_eq!(out.primary_currency, "exalted");
        assert_eq!(out.preselect_mode, "smart");
        assert_eq!(out.always_select_mods, "spirit, cast speed");
        assert_eq!(out.always_ignore_mods, "thorns");
        assert_eq!(out.theme, "oc-2");
        assert_eq!(out.chat_commands.len(), 2);
        assert_eq!(out.chat_commands[0].id, "badid");
        assert_eq!(out.chat_commands[0].command, "/hideout");
        assert_eq!(out.chat_commands[0].hotkey.as_deref(), Some("f5"));
        assert_eq!(out.chat_commands[1].id, "badid_2");
        assert_eq!(out.chat_commands[1].hotkey, None);
        assert_eq!(out.regex_hotkeys.len(), 1);
        assert_eq!(out.regex_hotkeys[0].id, "rx_1");
        assert_eq!(out.regex_hotkeys[0].label, "Maps");
        assert_eq!(out.regex_hotkeys[0].pattern, "!reflect");
        assert_eq!(out.regex_hotkeys[0].hotkey.as_deref(), Some("ctrl+9"));
        assert!(out.regex_hotkeys[0].paste);

        let clamped_low = AppSettings {
            auto_search_delay_ms: 1,
            stat_fill_mode: "percent".into(),
            stat_fill_percent: 10,
            max_fetch_listings: 1,
            ..AppSettings::default()
        }
        .sanitized();
        assert!((clamped_low.min_roll_tolerance - 0.9).abs() < f64::EPSILON);
        assert_eq!(clamped_low.auto_search_delay_ms, 100);
        assert_eq!(clamped_low.max_fetch_listings, 5);

        let exact = AppSettings {
            stat_fill_mode: "exact".into(),
            stat_fill_percent: 20,
            ..AppSettings::default()
        }
        .sanitized();
        assert!((exact.effective_min_tolerance() - 1.0).abs() < f64::EPSILON);
    }
}
