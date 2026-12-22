//! Chrome Native Messaging host (`io.bargain_poe2.sync`) and installer for automatic cookie sync.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bargain_platform::{TriggerCommand, send_trigger};
use bargain_trade::{CredentialsStore, TradeClient, TradeCredentials};
use rune::{AppHandle, OverlayHandle};
use serde_json::{Value, json};

use crate::state::{AppState, OverlayState};

pub const NATIVE_HOST_NAME: &str = "io.bargain_poe2.sync";
pub const DEFAULT_CHROME_EXTENSION_ID: &str = "njojiklbnfmncafiljlmjdgdamanbmhf";
const MAX_NATIVE_MSG_BYTES: usize = 65_536;

/// Worker body: runs one Chrome Native Messaging request/response exchange over stdio.
#[must_use]
pub fn run_native_host() -> ExitCode {
    let response = match read_native_message() {
        Ok(msg) => handle_native_message(&msg),
        Err(err) => json!({ "ok": false, "error": err }),
    };
    if let Err(err) = write_native_response(&response) {
        eprintln!("native-host write failed: {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Worker body: reads a single 4-byte LE length-prefixed JSON frame from stdin.
fn read_native_message() -> Result<Value, String> {
    let mut stdin = std::io::stdin().lock();
    let mut len_buf = [0u8; 4];
    stdin
        .read_exact(&mut len_buf)
        .map_err(|err| format!("read frame length: {err}"))?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > MAX_NATIVE_MSG_BYTES {
        return Err(format!("invalid native message length: {len}"));
    }
    let mut payload = vec![0u8; len];
    stdin
        .read_exact(&mut payload)
        .map_err(|err| format!("read frame body: {err}"))?;
    serde_json::from_slice(&payload).map_err(|err| format!("invalid JSON payload: {err}"))
}

/// Worker body: writes a single 4-byte LE length-prefixed JSON frame to stdout.
fn write_native_response(value: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|err| format!("encode JSON: {err}"))?;
    let len = u32::try_from(bytes.len()).map_err(|_| "response exceeds u32 length".to_owned())?;
    let mut stdout = std::io::stdout().lock();
    stdout
        .write_all(&len.to_le_bytes())
        .map_err(|err| format!("write frame length: {err}"))?;
    stdout
        .write_all(&bytes)
        .map_err(|err| format!("write frame body: {err}"))?;
    stdout.flush().map_err(|err| format!("flush stdout: {err}"))
}

fn non_empty_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Worker body: handles one parsed Native Messaging JSON command without echoing secrets.
fn handle_native_message(msg: &Value) -> Value {
    match msg.get("type").and_then(Value::as_str) {
        Some("ping") => json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "daemon_running": send_trigger(&TriggerCommand::Ping).is_ok(),
        }),
        Some("sync") => handle_sync_message(msg),
        _ => json!({ "ok": false, "error": "unsupported message type" }),
    }
}

/// Worker body: validates, merges, persists (`0600`), and signals daemon to reload cookies.
fn handle_sync_message(msg: &Value) -> Value {
    let poesessid = non_empty_string(msg, "poesessid");
    let cf_clearance = non_empty_string(msg, "cf_clearance");
    let user_agent = non_empty_string(msg, "user_agent");

    if poesessid.is_none() && cf_clearance.is_none() {
        return json!({
            "ok": false,
            "error": "no POESESSID or cf_clearance cookie found",
        });
    }

    let existing = CredentialsStore::load_default()
        .ok()
        .flatten()
        .unwrap_or_default();
    let merged = TradeCredentials {
        poesessid: poesessid.or(existing.poesessid),
        cf_clearance: cf_clearance.or(existing.cf_clearance),
        user_agent: user_agent.unwrap_or(existing.user_agent),
    };

    if let Err(err) = merged.cookie_header() {
        return json!({ "ok": false, "error": format!("invalid cookie: {err}") });
    }
    if let Err(err) = merged.validated_user_agent() {
        return json!({ "ok": false, "error": format!("invalid user_agent: {err}") });
    }
    if let Err(err) = CredentialsStore::save_default(&merged) {
        return json!({ "ok": false, "error": format!("failed to save credentials: {err}") });
    }

    let daemon_notified = send_trigger(&TriggerCommand::ReloadCredentials).is_ok();
    json!({
        "ok": true,
        "daemon_notified": daemon_notified,
        "has_poesessid": merged.poesessid.is_some(),
        "has_cf_clearance": merged.cf_clearance.is_some(),
    })
}

fn is_valid_extension_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

#[cfg(not(windows))]
fn resolve_config_root() -> Result<PathBuf, String> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Ok(PathBuf::from(xdg));
    }
    let home = std::env::var_os("HOME").ok_or_else(|| "HOME is unset".to_owned())?;
    Ok(PathBuf::from(home).join(".config"))
}

/// Worker body: installs Chrome/Chromium/Brave (and Edge on Windows) Native Messaging host manifests.
#[must_use]
pub fn run_install_chrome_host(extension_id: Option<&str>, binary: Option<&Path>) -> ExitCode {
    let ext_id = extension_id.unwrap_or(DEFAULT_CHROME_EXTENSION_ID);
    if !is_valid_extension_id(ext_id) {
        eprintln!(
            "install-chrome-host failed: invalid extension ID `{ext_id}` (expected 32 chars in a..=p)"
        );
        return ExitCode::FAILURE;
    }

    let exe_path = match binary {
        Some(path) => path.to_path_buf(),
        None => match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                eprintln!("install-chrome-host failed: resolve current_exe: {err}");
                return ExitCode::FAILURE;
            }
        },
    };
    let canonical = exe_path.canonicalize().unwrap_or(exe_path);
    let Some(exe_str) = canonical.to_str() else {
        eprintln!("install-chrome-host failed: binary path is not valid UTF-8");
        return ExitCode::FAILURE;
    };

    let manifest = json!({
        "name": NATIVE_HOST_NAME,
        "description": "Bargain PoE 2 local session cookie sync",
        "path": exe_str,
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{ext_id}/")],
    });
    let manifest_bytes = match serde_json::to_vec_pretty(&manifest) {
        Ok(bytes) => bytes,
        Err(err) => {
            eprintln!("install-chrome-host failed: serialize manifest: {err}");
            return ExitCode::FAILURE;
        }
    };

    #[cfg(windows)]
    {
        if let Err(err) = install_windows_chrome_host(&manifest_bytes) {
            eprintln!("install-chrome-host failed: {err}");
            return ExitCode::FAILURE;
        }
    }

    #[cfg(not(windows))]
    {
        let config_root = match resolve_config_root() {
            Ok(dir) => dir,
            Err(err) => {
                eprintln!("install-chrome-host failed: {err}");
                return ExitCode::FAILURE;
            }
        };

        let mut targets = vec![
            config_root
                .join("google-chrome")
                .join("NativeMessagingHosts"),
        ];
        for browser_dir in ["chromium", "BraveSoftware/Brave-Browser"] {
            let base = config_root.join(browser_dir);
            if base.is_dir() {
                targets.push(base.join("NativeMessagingHosts"));
            }
        }

        let file_name = format!("{NATIVE_HOST_NAME}.json");
        for dir in targets {
            if let Err(err) = std::fs::create_dir_all(&dir) {
                eprintln!(
                    "install-chrome-host failed: create {}: {err}",
                    dir.display()
                );
                return ExitCode::FAILURE;
            }
            let target = dir.join(&file_name);
            if let Err(err) = std::fs::write(&target, &manifest_bytes) {
                eprintln!(
                    "install-chrome-host failed: write {}: {err}",
                    target.display()
                );
                return ExitCode::FAILURE;
            }
            println!("installed {}", target.display());
        }
    }

    println!("extension_id: {ext_id}");
    println!("load unpacked in chrome://extensions -> Developer mode -> extensions/chrome-sync");
    ExitCode::SUCCESS
}

/// Worker body: writes the Windows Native Messaging manifest and registers HKCU browser keys.
#[cfg(windows)]
fn install_windows_chrome_host(manifest_bytes: &[u8]) -> Result<(), String> {
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| "APPDATA is unset".to_owned())?;
    let host_dir = PathBuf::from(appdata).join("bargain_poe2");
    std::fs::create_dir_all(&host_dir)
        .map_err(|err| format!("create {}: {err}", host_dir.display()))?;
    let manifest_path = host_dir.join(format!("{NATIVE_HOST_NAME}.json"));
    std::fs::write(&manifest_path, manifest_bytes)
        .map_err(|err| format!("write {}: {err}", manifest_path.display()))?;
    let manifest_str = manifest_path
        .to_str()
        .ok_or_else(|| "manifest path is not valid UTF-8".to_owned())?;

    for key in [
        format!(r"HKCU\Software\Google\Chrome\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\{NATIVE_HOST_NAME}"),
        format!(
            r"HKCU\Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\{NATIVE_HOST_NAME}"
        ),
    ] {
        let status = std::process::Command::new("reg")
            .args(["add", &key, "/ve", "/t", "REG_SZ", "/d", manifest_str, "/f"])
            .status()
            .map_err(|err| format!("run reg.exe for {key}: {err}"))?;
        if !status.success() {
            return Err(format!("reg.exe exited with {status} for {key}"));
        }
        println!("registered {key}");
    }
    println!("installed {}", manifest_path.display());
    Ok(())
}

#[allow(
    clippy::too_many_arguments,
    reason = "borrows worker-local settings, credentials, trade client, runtime, and handles directly"
)]
pub(crate) fn handle_import_curl(
    retry_overlay_search: bool,
    settings: &bargain_platform::AppSettings,
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
) {
    use bargain_platform::{ClipboardBackend, WaylandClipboard};
    use bargain_trade::parse_curl_credentials;

    let raw = match WaylandClipboard::new().and_then(|mut clip| clip.read_text()) {
        Ok(Some(text)) => text,
        Ok(None) => {
            report_import_error(
                "Clipboard has no text (e.g. empty or image) — Copy as cURL from pathofexile.com first."
                    .into(),
                retry_overlay_search,
                overlay,
                app,
            );
            return;
        }
        Err(err) => {
            report_import_error(
                format!("Clipboard read failed: {err}"),
                retry_overlay_search,
                overlay,
                app,
            );
            return;
        }
    };

    let parsed = match parse_curl_credentials(&raw) {
        Ok(creds) => creds,
        Err(err) => {
            report_import_error(err.to_string(), retry_overlay_search, overlay, app);
            return;
        }
    };

    let merged = TradeCredentials {
        poesessid: parsed.poesessid.or_else(|| credentials.poesessid.clone()),
        cf_clearance: parsed
            .cf_clearance
            .or_else(|| credentials.cf_clearance.clone()),
        user_agent: parsed.user_agent,
    };

    if let Err(err) = CredentialsStore::save_default(&merged) {
        report_import_error(
            format!("Failed to save imported credentials: {err}"),
            retry_overlay_search,
            overlay,
            app,
        );
        return;
    }

    let next_client = match TradeClient::new(merged.clone()) {
        Ok(client) => client,
        Err(err) => {
            report_import_error(
                format!("Saved, but trade client failed: {err}"),
                retry_overlay_search,
                overlay,
                app,
            );
            return;
        }
    };

    *credentials = merged.clone();
    *trade_client = Some(next_client);
    let has_sess = credentials
        .poesessid
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    overlay.update(move |s, _| s.has_poesessid = has_sess);

    let sess_state = if credentials.poesessid.is_some() {
        "set"
    } else {
        "missing"
    };
    let cf_state = if credentials.cf_clearance.is_some() {
        "set"
    } else {
        "missing"
    };
    let status_text = format!(
        "Imported from cURL for \"{}\" (POESESSID={sess_state}, cf_clearance={cf_state}).",
        settings.league
    );

    let curl_msg = status_text.clone();
    app.update(move |state, _| {
        state
            .poesessid
            .replace_str(merged.poesessid.as_deref().unwrap_or_default());
        state
            .cf_clearance
            .replace_str(merged.cf_clearance.as_deref().unwrap_or_default());
        state.user_agent = rune::TextEdit::new(merged.user_agent);
        state.curl_status = Some((curl_msg, false));
        state.status_message = Some((status_text, false));
    });

    crate::worker::handle_fetch_leagues(trade_client.as_ref(), runtime, app, false);
    if retry_overlay_search {
        overlay.update(|state, _| state.trigger_research());
    }
}

fn report_import_error(
    message: String,
    update_overlay: bool,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
) {
    eprintln!("bargain_poe2 import-curl: {message}");
    let app_msg = message.clone();
    let curl_msg = message.clone();
    app.update(move |state, _| {
        state.curl_status = Some((curl_msg, true));
        state.status_message = Some((app_msg, true));
    });
    if update_overlay {
        overlay.update(move |state, _| {
            if let crate::state::PriceCheckPhase::Active(active) = &mut state.phase {
                let browser_url = active.outcome.browser_url().to_owned();
                active.outcome = crate::state::SearchOutcome::Failed {
                    message,
                    browser_url,
                };
            }
        });
    }
}

/// Worker body: reloads persisted credentials from disk and updates trade client & UI state.
pub fn handle_reload_credentials(
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
) {
    let loaded = match CredentialsStore::load_default() {
        Ok(Some(creds)) => creds,
        Ok(None) => return,
        Err(err) => {
            eprintln!("bargain_poe2 reload credentials failed: {err}");
            return;
        }
    };

    let next_client = match TradeClient::new(loaded.clone()) {
        Ok(client) => client,
        Err(err) => {
            eprintln!("bargain_poe2 reload trade client failed: {err}");
            return;
        }
    };

    let has_sess = loaded
        .poesessid
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let sess_state = if has_sess { "set" } else { "missing" };
    let cf_state = if loaded.cf_clearance.is_some() {
        "set"
    } else {
        "missing"
    };
    let status =
        format!("Synced from Chrome extension (POESESSID={sess_state}, cf_clearance={cf_state}).");

    *credentials = loaded.clone();
    *trade_client = Some(next_client);
    overlay.update(move |state, _| state.has_poesessid = has_sess);
    app.update(move |state, _| {
        state
            .poesessid
            .replace_str(loaded.poesessid.as_deref().unwrap_or_default());
        state
            .cf_clearance
            .replace_str(loaded.cf_clearance.as_deref().unwrap_or_default());
        state.user_agent = rune::TextEdit::new(loaded.user_agent);
        state.curl_status = Some((status, false));
    });
}
