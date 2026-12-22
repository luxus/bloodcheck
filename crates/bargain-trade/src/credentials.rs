//! Local `0600` credential store with redacted `Debug` output and atomic writes.

use std::env;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
#[cfg(unix)]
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
    /// Resolves the platform state directory path for `credentials.json`.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if no suitable environment variable is set.
    pub fn default_path() -> Result<PathBuf, TradeError> {
        #[cfg(windows)]
        {
            if let Some(appdata) = env::var_os("APPDATA") {
                return Ok(PathBuf::from(appdata)
                    .join("bargain_poe2")
                    .join("credentials.json"));
            }
            Err(TradeError::CredentialsIo("APPDATA is unset".into()))
        }
        #[cfg(not(windows))]
        {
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
    }

    /// Loads credentials from `path` using `O_NOFOLLOW | O_NONBLOCK` and a hard byte cap.
    ///
    /// Returns `Ok(None)` when the file does not exist.
    ///
    /// # Errors
    /// Returns [`TradeError::CredentialsIo`] if `path` is a symlink, special file,
    /// oversized, unreadable, or malformed JSON.
    pub fn load_from(path: &Path) -> Result<Option<TradeCredentials>, TradeError> {
        let mut open_opts = OpenOptions::new();
        open_opts.read(true);
        #[cfg(unix)]
        open_opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        let file = match open_opts.open(path) {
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
        #[cfg(unix)]
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700)).map_err(|err| {
            TradeError::CredentialsIo(format!("chmod {}: {err}", parent.display()))
        })?;

        let serialized = serde_json::to_vec_pretty(creds)
            .map_err(|err| TradeError::CredentialsIo(format!("serialize JSON: {err}")))?;

        let tmp_path = parent.join(format!(".credentials.tmp.{}", std::process::id()));
        let mut tmp_opts = OpenOptions::new();
        tmp_opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        tmp_opts.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        let mut tmp = tmp_opts.open(&tmp_path).map_err(|err| {
            TradeError::CredentialsIo(format!("create temp {}: {err}", tmp_path.display()))
        })?;

        let write_result = (|| -> Result<(), TradeError> {
            tmp.write_all(&serialized)
                .map_err(|err| TradeError::CredentialsIo(format!("write temp: {err}")))?;
            tmp.sync_all()
                .map_err(|err| TradeError::CredentialsIo(format!("sync temp: {err}")))?;
            #[cfg(unix)]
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

const MAX_CURL_BYTES: usize = 64 * 1024;

/// Parses `POESESSID`, `cf_clearance`, and `User-Agent` from a browser-copied `cURL` command.
///
/// Supports Chrome/Firefox `"Copy as cURL (bash)"` multiline syntax (`-H`/`--header`,
/// `-b`/`--cookie`, `-A`/`--user-agent`, single and double quotes, backslash continuations).
///
/// # Errors
/// Returns [`TradeError::CredentialsIo`] if input is empty, oversized, malformed, contains
/// CR/LF/NUL control characters, or lacks both `POESESSID` and `cf_clearance`.
pub fn parse_curl_credentials(raw: &str) -> Result<TradeCredentials, TradeError> {
    if raw.trim().is_empty() {
        return Err(TradeError::CredentialsIo(
            "clipboard is empty — copy a pathofexile.com request as cURL first".into(),
        ));
    }
    if raw.len() > MAX_CURL_BYTES {
        return Err(TradeError::CredentialsIo(format!(
            "cURL input exceeded {MAX_CURL_BYTES} bytes"
        )));
    }

    let (mut poesessid, mut cf_clearance, mut user_agent) = match tokenize_shell_words(raw) {
        Ok(tokens) => extract_credentials_from_tokens(&tokens),
        Err(tokenize_err) => {
            let fallback = extract_fallback_credentials(raw);
            if fallback.0.is_none() && fallback.1.is_none() {
                return Err(tokenize_err);
            }
            fallback
        }
    };

    if poesessid.is_none() && cf_clearance.is_none() {
        let (fb_sess, fb_cf, fb_ua) = extract_fallback_credentials(raw);
        poesessid = fb_sess;
        cf_clearance = fb_cf;
        if user_agent.is_none() {
            user_agent = fb_ua;
        }
    }

    if poesessid.is_none() && cf_clearance.is_none() {
        return Err(TradeError::CredentialsIo(
            "no POESESSID or cf_clearance found in pasted cURL command".into(),
        ));
    }

    let creds = TradeCredentials {
        poesessid,
        cf_clearance,
        user_agent: user_agent.unwrap_or_else(default_user_agent),
    };
    let _ = creds.cookie_header()?;
    let _ = creds.validated_user_agent()?;
    Ok(creds)
}

fn extract_credentials_from_tokens(
    tokens: &[String],
) -> (Option<String>, Option<String>, Option<String>) {
    let mut poesessid: Option<String> = None;
    let mut cf_clearance: Option<String> = None;
    let mut user_agent: Option<String> = None;

    let mut idx = 0;
    while idx < tokens.len() {
        let tok = tokens[idx].as_str();
        match tok {
            "-H" | "--header" => {
                if let Some(val) = tokens.get(idx + 1) {
                    apply_curl_header(val, &mut poesessid, &mut cf_clearance, &mut user_agent);
                    idx += 1;
                }
            }
            "-b" | "--cookie" => {
                if let Some(val) = tokens.get(idx + 1) {
                    extract_cookie_pairs(val, &mut poesessid, &mut cf_clearance);
                    idx += 1;
                }
            }
            "-A" | "--user-agent" => {
                if let Some(val) = tokens.get(idx + 1) {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        user_agent = Some(trimmed.to_owned());
                    }
                    idx += 1;
                }
            }
            _ => {
                if let Some(val) = tok.strip_prefix("--header=") {
                    apply_curl_header(val, &mut poesessid, &mut cf_clearance, &mut user_agent);
                } else if let Some(val) = tok.strip_prefix("--cookie=") {
                    extract_cookie_pairs(val, &mut poesessid, &mut cf_clearance);
                } else if let Some(val) = tok.strip_prefix("--user-agent=") {
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        user_agent = Some(trimmed.to_owned());
                    }
                }
            }
        }
        idx += 1;
    }

    (poesessid, cf_clearance, user_agent)
}

fn extract_fallback_credentials(raw: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut poesessid: Option<String> = None;
    let mut cf_clearance: Option<String> = None;
    let mut user_agent: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line
            .trim()
            .trim_end_matches('\\')
            .trim_end_matches('^')
            .trim();
        if !line_quotes_balanced(trimmed) {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(pos) = lower.find("user-agent:") {
            let value = trim_fallback_value(&trimmed[pos + "user-agent:".len()..]);
            if !value.is_empty() && user_agent.is_none() {
                user_agent = Some(value.to_owned());
            }
        }
        if let Some(pos) = lower.find("cookie:") {
            let value = trim_fallback_value(&trimmed[pos + "cookie:".len()..]);
            extract_cookie_pairs(value, &mut poesessid, &mut cf_clearance);
        }
        if lower.starts_with("-b ") || lower.starts_with("--cookie ") {
            let rest = trimmed
                .split_once(' ')
                .map_or("", |(_, tail)| trim_fallback_value(tail));
            extract_cookie_pairs(rest, &mut poesessid, &mut cf_clearance);
        }
        if lower.starts_with("-a ") || lower.starts_with("--user-agent ") {
            let rest = trimmed
                .split_once(' ')
                .map_or("", |(_, tail)| trim_fallback_value(tail));
            if !rest.is_empty() && user_agent.is_none() {
                user_agent = Some(rest.to_owned());
            }
        }
    }

    (poesessid, cf_clearance, user_agent)
}

fn line_quotes_balanced(line: &str) -> bool {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            _ => {}
        }
    }
    !in_single && !in_double
}

fn trim_fallback_value(raw: &str) -> &str {
    let stripped = raw.trim().strip_prefix("$'").map_or_else(
        || raw.trim().trim_matches(|c| matches!(c, '\'' | '"')),
        |inner| inner.trim_end_matches('\''),
    );
    stripped.trim()
}

fn apply_curl_header(
    header: &str,
    poesessid: &mut Option<String>,
    cf_clearance: &mut Option<String>,
    user_agent: &mut Option<String>,
) {
    let Some((name, value)) = header.split_once(':') else {
        return;
    };
    let lower = name.trim().to_ascii_lowercase();
    match lower.as_str() {
        "cookie" => extract_cookie_pairs(value, poesessid, cf_clearance),
        "user-agent" => {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                *user_agent = Some(trimmed.to_owned());
            }
        }
        _ => {}
    }
}

fn extract_cookie_pairs(
    raw: &str,
    poesessid: &mut Option<String>,
    cf_clearance: &mut Option<String>,
) {
    for part in raw.split(';') {
        let Some((key, value)) = part.split_once('=') else {
            continue;
        };
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        match key.trim() {
            "POESESSID" => *poesessid = Some(trimmed.to_owned()),
            "cf_clearance" => *cf_clearance = Some(trimmed.to_owned()),
            _ => {}
        }
    }
}

fn tokenize_shell_words(input: &str) -> Result<Vec<String>, TradeError> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            ' ' | '\t' | '\r' | '\n' => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            '\\' => match chars.peek().copied() {
                Some('\n') => {
                    let _ = chars.next();
                }
                Some('\r') => {
                    let _ = chars.next();
                    if chars.peek().copied() == Some('\n') {
                        let _ = chars.next();
                    }
                }
                Some(next) => {
                    let _ = chars.next();
                    current.push(next);
                    in_word = true;
                }
                None => {}
            },
            '$' if chars.peek().copied() == Some('\'') => {
                let _ = chars.next();
                in_word = true;
                parse_ansi_c_quoted(&mut chars, &mut current)?;
            }
            '\'' => {
                in_word = true;
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(c);
                }
                if !closed {
                    return Err(TradeError::CredentialsIo(
                        "unterminated single quote in cURL command".into(),
                    ));
                }
            }
            '"' => {
                in_word = true;
                let mut closed = false;
                while let Some(c) = chars.next() {
                    if c == '"' {
                        closed = true;
                        break;
                    }
                    if c == '\\'
                        && let Some(escaped) = chars.next()
                    {
                        match escaped {
                            '"' | '\\' | '$' | '`' => current.push(escaped),
                            '\n' => {}
                            other => {
                                current.push('\\');
                                current.push(other);
                            }
                        }
                    } else {
                        current.push(c);
                    }
                }
                if !closed {
                    return Err(TradeError::CredentialsIo(
                        "unterminated double quote in cURL command".into(),
                    ));
                }
            }
            other => {
                current.push(other);
                in_word = true;
            }
        }
    }

    if in_word {
        words.push(current);
    }
    Ok(words)
}

fn parse_ansi_c_quoted(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    out: &mut String,
) -> Result<(), TradeError> {
    let mut closed = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            closed = true;
            break;
        }
        if c == '\\'
            && let Some(escaped) = chars.next()
        {
            match escaped {
                '\'' => out.push('\''),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    if !closed {
        return Err(TradeError::CredentialsIo(
            "unterminated ANSI-C quote in cURL command".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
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

        #[cfg(unix)]
        {
            let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            assert_eq!(file_mode, 0o600);
        }

        let loaded = CredentialsStore::load_from(&path).unwrap().unwrap();
        assert_eq!(loaded, creds);
        assert_eq!(
            loaded.cookie_header().unwrap().as_deref(),
            Some("POESESSID=secret-session-value; cf_clearance=secret-cf-value")
        );
    }

    #[test]
    fn rejects_symlinks_and_crlf_injection() {
        #[cfg(unix)]
        {
            let tmp = tempfile::tempdir().unwrap();
            let real = tmp.path().join("real.json");
            let link = tmp.path().join("link.json");
            fs::write(&real, "{}").unwrap();
            symlink(&real, &link).unwrap();

            let err = CredentialsStore::load_from(&link).unwrap_err();
            assert!(matches!(err, TradeError::CredentialsIo(_)));
        }

        let bad = TradeCredentials {
            poesessid: Some("abc\r\nInjected: 1".into()),
            cf_clearance: None,
            user_agent: "Test".into(),
        };
        assert!(bad.cookie_header().is_err());
    }

    #[test]
    fn parses_chrome_and_firefox_curl_commands() {
        let chrome = "curl 'https://www.pathofexile.com/api/trade2/data/leagues' \\\n\
  -H 'accept: application/json' \\\n\
  -b 'foo=bar; POESESSID=sess_abc123; cf_clearance=cf_xyz789' \\\n\
  -H 'user-agent: Mozilla/5.0 Chrome/159.0'";
        let creds = parse_curl_credentials(chrome).unwrap();
        assert_eq!(creds.poesessid.as_deref(), Some("sess_abc123"));
        assert_eq!(creds.cf_clearance.as_deref(), Some("cf_xyz789"));
        assert_eq!(creds.user_agent, "Mozilla/5.0 Chrome/159.0");

        let firefox = r#"curl "https://www.pathofexile.com/trade2" -H "Cookie: POESESSID=ff_sess; cf_clearance=ff_cf" -A "Mozilla/5.0 \"Custom\"/1.0""#;
        let ff_creds = parse_curl_credentials(firefox).unwrap();
        assert_eq!(ff_creds.poesessid.as_deref(), Some("ff_sess"));
        assert_eq!(ff_creds.cf_clearance.as_deref(), Some("ff_cf"));
        assert_eq!(ff_creds.user_agent, "Mozilla/5.0 \"Custom\"/1.0");
    }

    #[test]
    fn parses_ansi_c_quoted_chrome_curl_commands() {
        let chrome = "curl 'https://www.pathofexile.com/api/trade2/search/poe2/Standard' \\\n\
  -H $'cookie: POESESSID=ansi_sess; cf_clearance=ansi_cf' \\\n\
  -H $'user-agent: Mozilla/5.0 Chrome/160.0' \\\n\
  --data-raw $'{\"a\":\"b\\'c\"}'";
        let creds = parse_curl_credentials(chrome).unwrap();
        assert_eq!(creds.poesessid.as_deref(), Some("ansi_sess"));
        assert_eq!(creds.cf_clearance.as_deref(), Some("ansi_cf"));
        assert_eq!(creds.user_agent, "Mozilla/5.0 Chrome/160.0");

        let b_flag = "curl 'https://www.pathofexile.com/api/trade2/data/leagues' \\\n\
  -b $'foo=bar; POESESSID=b_sess; cf_clearance=b_cf' \\\n\
  -H 'User-Agent: Mozilla/5.0 BFlag/1.0'";
        let b_creds = parse_curl_credentials(b_flag).unwrap();
        assert_eq!(b_creds.poesessid.as_deref(), Some("b_sess"));
        assert_eq!(b_creds.cf_clearance.as_deref(), Some("b_cf"));
        assert_eq!(b_creds.user_agent, "Mozilla/5.0 BFlag/1.0");
    }

    #[test]
    fn fallback_handles_malformed_unrelated_body_quotes() {
        let raw = "curl 'https://www.pathofexile.com/api/trade2/search/poe2/Standard' \\\n\
  -H 'Cookie: POESESSID=fb_sess; cf_clearance=fb_cf' \\\n\
  -H 'User-Agent: Mozilla/5.0 Fallback/1.0' \\\n\
  --data-raw '{\"broken\": \"unterminated";
        let creds = parse_curl_credentials(raw).unwrap();
        assert_eq!(creds.poesessid.as_deref(), Some("fb_sess"));
        assert_eq!(creds.cf_clearance.as_deref(), Some("fb_cf"));
        assert_eq!(creds.user_agent, "Mozilla/5.0 Fallback/1.0");
    }

    #[test]
    fn curl_parser_rejects_empty_missing_cookies_and_control_chars() {
        assert!(parse_curl_credentials("   ").is_err());
        assert!(parse_curl_credentials("curl 'https://example.com' -H 'accept: */*'").is_err());
        assert!(parse_curl_credentials("curl -H 'Cookie: POESESSID=ok\r\nEvil: 1'").is_err());
        assert!(parse_curl_credentials("curl -H 'Cookie: POESESSID=unterminated").is_err());
    }
}
