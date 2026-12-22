//! Background GitHub release checker, `AppImage` updater, and clean restart helper.

use std::process::Command;
use std::sync::mpsc::Sender;
use std::thread;

use bargain_trade::{
    UpdateTarget, detect_update_target, download_and_verify_asset, fetch_latest_release,
    swap_binary, sweep_stale_update_artifacts,
};
use rune::AppHandle;

use crate::state::AppState;
use crate::worker::WorkerCommand;

/// Lifecycle state displayed in Settings → General → Updates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        tag: String,
        notes_url: String,
        asset_url: Option<String>,
        sha256_url: Option<String>,
        can_self_update: bool,
        channel_hint: Option<String>,
    },
    Downloading,
    ReadyToRestart {
        tag: String,
    },
    Failed(String),
}

/// Sweeps stale update artifacts on startup and optionally spawns a non-blocking release check.
pub fn init_updater_on_startup(auto_check: bool, app: &AppHandle<AppState>) {
    let target = detect_update_target();
    if let UpdateTarget::Swap(ref path) = target {
        sweep_stale_update_artifacts(path);
    }
    if auto_check && !matches!(target, UpdateTarget::Dev) {
        spawn_update_check(app.clone());
    }
}

/// Spawns a background thread checking GitHub Releases for a newer version.
pub fn spawn_update_check(app: AppHandle<AppState>) {
    app.update(|state, _| {
        state.update_status = UpdateStatus::Checking;
    });
    thread::spawn(move || {
        let status = run_update_check();
        app.update(move |state, _| {
            state.update_status = status;
        });
    });
}

/// Worker body: fetches latest GitHub release metadata on a single-threaded Tokio runtime.
fn run_update_check() -> UpdateStatus {
    let current = env!("CARGO_PKG_VERSION");
    let target = detect_update_target();
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => return UpdateStatus::Failed(format!("Runtime init failed: {err}")),
    };
    match rt.block_on(fetch_latest_release(current)) {
        Ok(None) => UpdateStatus::UpToDate,
        Ok(Some(info)) => {
            let (asset_url, sha256_url, can_self_update, channel_hint) = match target {
                UpdateTarget::Swap(_) => match info.appimage_asset {
                    Some(asset) => (Some(asset.download_url), Some(asset.sha256_url), true, None),
                    None => (
                        None,
                        None,
                        false,
                        Some(
                            "Release binary missing for this platform — download manually.".into(),
                        ),
                    ),
                },
                UpdateTarget::Managed(channel) => {
                    (None, None, false, Some(channel.hint().to_owned()))
                }
                UpdateTarget::Dev => (
                    None,
                    None,
                    false,
                    Some("Development build — update via git / nix.".to_owned()),
                ),
            };
            UpdateStatus::Available {
                tag: info.tag,
                notes_url: info.notes_url,
                asset_url,
                sha256_url,
                can_self_update,
                channel_hint,
            }
        }
        Err(err) => UpdateStatus::Failed(err.to_string()),
    }
}

/// Spawns a background thread downloading, SHA-256 verifying, and swapping the `AppImage`.
pub fn spawn_update_apply(
    tag: String,
    asset_url: String,
    sha256_url: String,
    app: AppHandle<AppState>,
) {
    app.update(|state, _| {
        state.update_status = UpdateStatus::Downloading;
    });
    thread::spawn(move || {
        let status = run_update_apply(&tag, &asset_url, &sha256_url);
        app.update(move |state, _| {
            state.update_status = status;
        });
    });
}

/// Worker body: downloads the update asset, verifies its SHA-256 checksum, and swaps it atomically.
fn run_update_apply(tag: &str, asset_url: &str, sha256_url: &str) -> UpdateStatus {
    let UpdateTarget::Swap(target_path) = detect_update_target() else {
        return UpdateStatus::Failed(
            "In-place updates are only supported for AppImage / portable .exe builds.".into(),
        );
    };
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => return UpdateStatus::Failed(format!("Runtime init failed: {err}")),
    };
    let bytes = match rt.block_on(download_and_verify_asset(asset_url, sha256_url)) {
        Ok(b) => b,
        Err(err) => return UpdateStatus::Failed(err.to_string()),
    };
    if let Err(err) = swap_binary(&target_path, &bytes) {
        return UpdateStatus::Failed(err.to_string());
    }
    UpdateStatus::ReadyToRestart {
        tag: tag.to_owned(),
    }
}

/// Worker body: relaunches the updated executable (`APPIMAGE` or `current_exe`) and exits the current daemon.
pub fn restart_after_update(worker_tx: &Sender<WorkerCommand>, app: &AppHandle<AppState>) {
    let exe = match detect_update_target() {
        UpdateTarget::Swap(path) => path,
        _ => match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                let msg = format!("Restart failed: {err}");
                app.update(move |state, _| {
                    state.update_status = UpdateStatus::Failed(msg);
                });
                return;
            }
        },
    };
    if let Err(err) = Command::new(&exe).spawn() {
        let msg = format!("Failed to relaunch {}: {err}", exe.display());
        app.update(move |state, _| {
            state.update_status = UpdateStatus::Failed(msg);
        });
        return;
    }
    let _ = worker_tx.send(WorkerCommand::Quit);
    app.quit();
}
