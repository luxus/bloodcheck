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

/// Result of installing/updating the Chrome Native Messaging host manifest.
pub struct ChromeHostInstallResult {
    pub manifest_path: PathBuf,
    pub exe_path: PathBuf,
    pub targets: Vec<String>,
}

fn normalize_exe_path(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        bargain_platform::normalize_windows_path(&canonical)
    }
    #[cfg(not(windows))]
    {
        canonical
    }
}

/// Worker body: merges existing allowed origins with `expected_origin` from an existing manifest.
fn collect_allowed_origins(manifest_path: &Path, expected_origin: &str) -> Vec<String> {
    let mut origins = vec![expected_origin.to_owned()];
    let Ok(bytes) = std::fs::read(manifest_path) else {
        return origins;
    };
    let Ok(parsed) = serde_json::from_slice::<Value>(&bytes) else {
        return origins;
    };
    if let Some(arr) = parsed.get("allowed_origins").and_then(Value::as_array) {
        for item in arr {
            if let Some(origin) = item.as_str()
                && origin.starts_with("chrome-extension://")
                && origin.ends_with('/')
                && !origins.iter().any(|existing| existing == origin)
            {
                origins.push(origin.to_owned());
            }
        }
    }
    origins
}

/// Worker body: writes a Chrome Native Messaging manifest JSON file to disk.
fn write_manifest_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|err| format!("write {}: {err}", path.display()))
}

/// Worker body: installs Chrome/Chromium/Brave (and Edge/Vivaldi on Windows) Native Messaging host manifests.
///
/// # Errors
/// Returns a descriptive error string when validation, manifest I/O, or registry writes fail.
pub fn install_chrome_host(
    extension_id: Option<&str>,
    binary: Option<&Path>,
    only_existing_browsers: bool,
) -> Result<ChromeHostInstallResult, String> {
    let ext_id = extension_id.unwrap_or(DEFAULT_CHROME_EXTENSION_ID);
    if !is_valid_extension_id(ext_id) {
        return Err(format!(
            "invalid extension ID `{ext_id}` (expected 32 chars in a..=p)"
        ));
    }

    let raw_exe = match binary {
        Some(path) => path.to_path_buf(),
        None => std::env::current_exe().map_err(|err| format!("resolve current_exe: {err}"))?,
    };
    let exe_path = normalize_exe_path(&raw_exe);
    let Some(exe_str) = exe_path.to_str() else {
        return Err("binary path is not valid UTF-8".to_owned());
    };
    let expected_origin = format!("chrome-extension://{ext_id}/");

    #[cfg(windows)]
    {
        let _ = only_existing_browsers;
        let appdata = std::env::var_os("APPDATA").ok_or_else(|| "APPDATA is unset".to_owned())?;
        let host_dir = PathBuf::from(appdata).join("bargain_poe2");
        let manifest_path = host_dir.join(format!("{NATIVE_HOST_NAME}.json"));
        let allowed_origins = collect_allowed_origins(&manifest_path, &expected_origin);
        let manifest = json!({
            "name": NATIVE_HOST_NAME,
            "description": "Bargain PoE 2 local session cookie sync",
            "path": exe_str,
            "type": "stdio",
            "allowed_origins": allowed_origins,
        });
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|err| format!("serialize manifest: {err}"))?;
        std::fs::create_dir_all(&host_dir)
            .map_err(|err| format!("create {}: {err}", host_dir.display()))?;
        write_manifest_file(&manifest_path, &manifest_bytes)?;
        let targets =
            bargain_platform::register_native_messaging_host(NATIVE_HOST_NAME, &manifest_path)
                .map_err(|err| err.to_string())?;
        Ok(ChromeHostInstallResult {
            manifest_path,
            exe_path,
            targets,
        })
    }

    #[cfg(not(windows))]
    {
        let config_root = resolve_config_root()?;
        let mut dirs = Vec::new();
        let chrome_dir = config_root.join("google-chrome");
        if !only_existing_browsers || chrome_dir.is_dir() {
            dirs.push(chrome_dir.join("NativeMessagingHosts"));
        }
        for browser_dir in ["chromium", "BraveSoftware/Brave-Browser"] {
            let base = config_root.join(browser_dir);
            if base.is_dir() {
                dirs.push(base.join("NativeMessagingHosts"));
            }
        }
        let file_name = format!("{NATIVE_HOST_NAME}.json");
        let mut targets = Vec::with_capacity(dirs.len());
        let mut last_manifest = PathBuf::new();
        for dir in dirs {
            std::fs::create_dir_all(&dir)
                .map_err(|err| format!("create {}: {err}", dir.display()))?;
            let target = dir.join(&file_name);
            let allowed_origins = collect_allowed_origins(&target, &expected_origin);
            let manifest = json!({
                "name": NATIVE_HOST_NAME,
                "description": "Bargain PoE 2 local session cookie sync",
                "path": exe_str,
                "type": "stdio",
                "allowed_origins": allowed_origins,
            });
            let manifest_bytes = serde_json::to_vec_pretty(&manifest)
                .map_err(|err| format!("serialize manifest: {err}"))?;
            write_manifest_file(&target, &manifest_bytes)?;
            targets.push(target.display().to_string());
            last_manifest = target;
        }
        Ok(ChromeHostInstallResult {
            manifest_path: last_manifest,
            exe_path,
            targets,
        })
    }
}

/// Worker body: discovers a local `extensions/chrome-sync` folder next to the executable or cwd.
#[must_use]
pub fn discover_chrome_extension_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let normalized_dir = normalize_exe_path(exe_dir);
        candidates.push(normalized_dir.join("extensions").join("chrome-sync"));
        candidates.push(normalized_dir.join("chrome-sync"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("extensions").join("chrome-sync"));
    }
    candidates
        .into_iter()
        .find(|dir| dir.join("manifest.json").is_file())
}

/// Worker body: spawns the platform file manager for `path`.
fn spawn_folder_opener(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(not(windows))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(path).spawn().map(|_| ())
}

/// Worker body: opens an existing local folder in the OS file manager outside the UI event loop.
pub(crate) fn handle_open_folder(path: &Path, app: &AppHandle<AppState>) {
    if !path.is_dir() {
        app.update(|state, tx| {
            state.notify_tx("Extension folder not found on disk.", true, tx);
        });
        return;
    }
    if let Err(err) = spawn_folder_opener(path) {
        let msg = format!("Failed to open folder: {err}");
        app.update(move |state, tx| {
            state.notify_tx(msg, true, tx);
        });
    }
}

/// Worker body: idempotently registers the Chrome Native Messaging host on daemon startup.
///
/// # Errors
/// Returns an error string if manifest generation or registration fails.
pub fn ensure_chrome_host_registered() -> Result<ChromeHostInstallResult, String> {
    install_chrome_host(None, None, true)
}

/// Worker body: installs Chrome/Chromium/Brave (and Edge/Vivaldi on Windows) Native Messaging host manifests.
pub fn run_install_chrome_host(extension_id: Option<&str>, binary: Option<&Path>) -> ExitCode {
    let ext_id = extension_id.unwrap_or(DEFAULT_CHROME_EXTENSION_ID);
    match install_chrome_host(extension_id, binary, false) {
        Ok(result) => {
            for target in &result.targets {
                println!("registered {target}");
            }
            if !result.manifest_path.as_os_str().is_empty() {
                println!("installed {}", result.manifest_path.display());
            }
            println!("binary: {}", result.exe_path.display());
            println!("extension_id: {ext_id}");
            println!(
                "load unpacked in chrome://extensions -> Developer mode -> extensions/chrome-sync"
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("install-chrome-host failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Worker body: handles the Settings UI button to register the Chrome Native Messaging host.
pub(crate) fn handle_install_chrome_host(app: &AppHandle<AppState>) {
    match install_chrome_host(None, None, false) {
        Ok(result) => {
            let status = format!(
                "Registered ({} browser target(s)) → {}",
                result.targets.len(),
                result.exe_path.display()
            );
            let notice = "Chrome Native Messaging host registered.".to_owned();
            app.update(move |state, tx| {
                state.chrome_host_status = Some((status, false));
                state.notify_tx(notice, false, tx);
            });
        }
        Err(err) => {
            let msg = format!("Registration failed: {err}");
            let notice = msg.clone();
            app.update(move |state, tx| {
                state.chrome_host_status = Some((msg, true));
                state.notify_tx(notice, true, tx);
            });
        }
    }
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
    app.update(move |state, tx| {
        sync_credentials_into_state(state, &merged);
        state.saved_credentials = merged;
        state.curl_status = Some((curl_msg, false));
        state.notify_tx(status_text, false, tx);
    });

    crate::worker::handle_fetch_leagues(trade_client.as_ref(), runtime, app, false, false);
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
    app.update(move |state, tx| {
        state.curl_status = Some((curl_msg, true));
        state.notify_tx(app_msg, true, tx);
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
    runtime: &tokio::runtime::Runtime,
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
        sync_credentials_into_state(state, &loaded);
        state.saved_credentials = loaded;
        state.curl_status = Some((status, false));
    });
    crate::worker::handle_fetch_leagues(trade_client.as_ref(), runtime, app, false, false);
}

fn sync_credentials_into_state(state: &mut AppState, creds: &TradeCredentials) {
    state.has_poesessid = creds
        .poesessid
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    state
        .poesessid
        .replace_str(creds.poesessid.as_deref().unwrap_or_default());
    state
        .cf_clearance
        .replace_str(creds.cf_clearance.as_deref().unwrap_or_default());
    state.editing_poesessid = false;
    state.editing_cf_clearance = false;
    state.cf_clearance_draft = rune::SecretInput::empty();
    state.user_agent = rune::TextEdit::new(creds.user_agent.clone());
}
