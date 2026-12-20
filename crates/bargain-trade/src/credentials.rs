//! Local `0600` credential store with redacted `Debug` output and atomic writes.

use std::env;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::TradeError;

const MAX_CREDENTIALS_BYTES: u64 = 16 * 1024;
const DEFAULT_USER_AGENT: &str = "bargain_poe2/0.1 (+https://github.com/luxus/bargain_poe2)";

/// Manual browser-copied session credentials used for `trade2` requests.
///
/// Cookie values are redacted from `Debug` output so secrets never leak into logs.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TradeCredentials {
    #[serde(default)]
    pub poesessid: Option<String>,
    #[serde(default)]
    pub cf_clearance: Option<String>,
    #[serde(default = "default_user_agent")]
    pub user_agent: String,
}

impl Default for TradeCredentials {
    fn default() -> Self {
        Self {
            poesessid: None,
            cf_clearance: None,
            user_agent: default_user_agent(),
        }
    }
}

impl fmt::Debug for TradeCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TradeCredentials")
            .field("poesessid", &self.poesessid.as_ref().map(|_| "<redacted>"))
            .field(
                "cf_clearance",
                &self.cf_clearance.as_ref().map(|_| "<redacted>"),
            )
            .field("user_agent", &self.user_agent)
            .finish()
    }
}

impl TradeCredentials {
    /// Builds a validated `Cookie` header value, rejecting CR/LF injection.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if a cookie contains CR or LF characters.
    pub fn cookie_header(&self) -> Result<Option<String>, TradeError> {
        let mut parts = Vec::new();
        if let Some(sess) = &self.poesessid {
            let trimmed = sess.trim();
            if !trimmed.is_empty() {
                validate_header_token("POESESSID", trimmed)?;
                parts.push(format!("POESESSID={trimmed}"));
            }
        }
        if let Some(cf) = &self.cf_clearance {
            let trimmed = cf.trim();
            if !trimmed.is_empty() {
                validate_header_token("cf_clearance", trimmed)?;
                parts.push(format!("cf_clearance={trimmed}"));
            }
        }
        if parts.is_empty() {
            Ok(None)
        } else {
            Ok(Some(parts.join("; ")))
        }
    }

    /// Validates and returns the configured `User-Agent` header value.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if the user agent contains CR or LF characters.
    pub fn validated_user_agent(&self) -> Result<&str, TradeError> {
        let trimmed = self.user_agent.trim();
        let effective = if trimmed.is_empty() {
            DEFAULT_USER_AGENT
        } else {
            trimmed
        };
        validate_header_token("User-Agent", effective)?;
        Ok(effective)
    }
}

fn default_user_agent() -> String {
    DEFAULT_USER_AGENT.to_owned()
}

fn validate_header_token(name: &str, value: &str) -> Result<(), TradeError> {
    if value.contains(['\r', '\n', '\0']) {
        return Err(TradeError::CredentialsIo(format!(
            "{name} contains forbidden control characters"
        )));
    }
    Ok(())
}

/// XDG-state-backed credential store enforcing `0700` directory and `0600` file modes.
pub struct CredentialsStore;

impl CredentialsStore {
    /// Resolves `$XDG_STATE_HOME/bargain_poe2/credentials.json` (fallback `~/.local/state`).
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if neither `XDG_STATE_HOME` nor `HOME` is set.
    pub fn default_path() -> Result<PathBuf, TradeError> {
        if let Some(state) = env::var_os("XDG_STATE_HOME") {
            return Ok(PathBuf::from(state)
                .join("bargain_poe2")
                .join("credentials.json"));
        }
        if let Some(home) = env::var_os("HOME") {
            return Ok(PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("bargain_poe2")
                .join("credentials.json"));
        }
        Err(TradeError::CredentialsIo(
            "neither XDG_STATE_HOME nor HOME is set".into(),
        ))
    }

    /// Loads credentials from `path` using `O_NOFOLLOW | O_NONBLOCK` and a hard byte cap.
    ///
    /// Returns `Ok(None)` when the file does not exist.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if `path` is a symlink, special file,
    /// oversized, unreadable, or malformed JSON.
    pub fn load_from(path: &Path) -> Result<Option<TradeCredentials>, TradeError> {
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(f) => f,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(TradeError::CredentialsIo(format!(
                    "open {}: {err}",
                    path.display()
                )));
            }
        };

        let meta = file
            .metadata()
            .map_err(|err| TradeError::CredentialsIo(format!("stat {}: {err}", path.display())))?;
        if !meta.is_file() {
            return Err(TradeError::CredentialsIo(format!(
                "{} is not a regular file",
                path.display()
            )));
        }

        let mut buf = Vec::new();
        file.take(MAX_CREDENTIALS_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|err| TradeError::CredentialsIo(format!("read {}: {err}", path.display())))?;
        if buf.len() as u64 > MAX_CREDENTIALS_BYTES {
            return Err(TradeError::CredentialsIo(format!(
                "credentials file exceeded {MAX_CREDENTIALS_BYTES} bytes"
            )));
        }

        let creds: TradeCredentials = serde_json::from_slice(&buf)
            .map_err(|err| TradeError::CredentialsIo(format!("parse JSON: {err}")))?;
        let _ = creds.cookie_header()?;
        let _ = creds.validated_user_agent()?;
        Ok(Some(creds))
    }

    /// Writes credentials atomically to `path` with `0700` parent directory and `0600` file mode.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] on invalid values or filesystem failures.
    pub fn save_to(path: &Path, creds: &TradeCredentials) -> Result<(), TradeError> {
        let _ = creds.cookie_header()?;
        let _ = creds.validated_user_agent()?;

        let parent = path
            .parent()
            .ok_or_else(|| TradeError::CredentialsIo("credentials path has no parent".into()))?;
        fs::create_dir_all(parent).map_err(|err| {
            TradeError::CredentialsIo(format!("mkdir {}: {err}", parent.display()))
        })?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(|err| {
            TradeError::CredentialsIo(format!("chmod {}: {err}", parent.display()))
        })?;

        let serialized = serde_json::to_vec_pretty(creds)
            .map_err(|err| TradeError::CredentialsIo(format!("serialize JSON: {err}")))?;

        let tmp_path = parent.join(format!(".credentials.tmp.{}", std::process::id()));
        let mut tmp = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp_path)
            .map_err(|err| {
                TradeError::CredentialsIo(format!("create temp {}: {err}", tmp_path.display()))
            })?;

        let write_result = (|| -> Result<(), TradeError> {
            tmp.write_all(&serialized)
                .map_err(|err| TradeError::CredentialsIo(format!("write temp: {err}")))?;
            tmp.sync_all()
                .map_err(|err| TradeError::CredentialsIo(format!("sync temp: {err}")))?;
            fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))
                .map_err(|err| TradeError::CredentialsIo(format!("chmod temp: {err}")))?;
            drop(tmp);
            fs::rename(&tmp_path, path)
                .map_err(|err| TradeError::CredentialsIo(format!("rename temp: {err}")))?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result
    }

    /// Loads credentials from the default XDG path.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] on path or file errors.
    pub fn load_default() -> Result<Option<TradeCredentials>, TradeError> {
        let path = Self::default_path()?;
        Self::load_from(&path)
    }

    /// Saves credentials atomically to the default XDG path.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] on path or file errors.
    pub fn save_default(creds: &TradeCredentials) -> Result<(), TradeError> {
        let path = Self::default_path()?;
        Self::save_to(&path, creds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn saves_loads_atomically_with_strict_modes_and_redacts_debug() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("state");
        let path = dir.join("credentials.json");

        let creds = TradeCredentials {
            poesessid: Some("secret-session-value".into()),
            cf_clearance: Some("secret-cf-value".into()),
            user_agent: "Mozilla/5.0 Test".into(),
        };
        let debug_str = format!("{creds:?}");
        assert!(!debug_str.contains("secret-session-value"));
        assert!(!debug_str.contains("secret-cf-value"));
        assert!(debug_str.contains("<redacted>"));

        CredentialsStore::save_to(&path, &creds).unwrap();

        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);

        let loaded = CredentialsStore::load_from(&path).unwrap().unwrap();
        assert_eq!(loaded, creds);
        assert_eq!(
            loaded.cookie_header().unwrap().as_deref(),
            Some("POESESSID=secret-session-value; cf_clearance=secret-cf-value")
        );
    }

    #[test]
    fn rejects_symlinks_and_crlf_injection() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real.json");
        let link = tmp.path().join("link.json");
        fs::write(&real, "{}").unwrap();
        symlink(&real, &link).unwrap();

        let err = CredentialsStore::load_from(&link).unwrap_err();
        assert!(matches!(err, TradeError::CredentialsIo(_)));

        let bad = TradeCredentials {
            poesessid: Some("abc\r\nInjected: 1".into()),
            cf_clearance: None,
            user_agent: "Test".into(),
        };
        assert!(bad.cookie_header().is_err());
    }
}
