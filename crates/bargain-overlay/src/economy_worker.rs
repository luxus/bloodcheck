//! Cached `poe.ninja` / `poe2scout` economy refresh coordinator and overlay placement helpers.

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;

use std::time::Duration;

use bargain_parser::{ParsedItem, Rarity};
use bargain_platform::{
    ClipboardTarget, CompositorKind, CopyTiming, HyprlandClient, ModifierKey, OverlayRect,
    PlatformError, UinputInjector, WaylandClipboard, X11Clipboard, copy_item_with_sentinel,
    detect_compositor, detect_gamescope, is_poe2_window, placement_for_cursor,
};
use bargain_trade::{
    CredentialsStore, DEFAULT_ECONOMY_TTL_SECS, EconomyCacheStore, EconomyClient, EconomyEntry,
    EconomySnapshot, STARTUP_ECONOMY_MIN_AGE_SECS, StatsCacheStore, TradeClient, now_unix_secs,
};
use rune::{AppHandle, OverlayHandle};

use crate::popup_view::{compact_popup_height, popup_height_for_mods};
use crate::state::{AppState, OverlayState};
use crate::worker::{OVERLAY_HEIGHT, OVERLAY_WIDTH, WorkerCommand};

/// Holds the active league's cached economy snapshot and coordinates background refreshes.
#[derive(Default)]
pub struct EconomyManager {
    snapshot: Option<Arc<EconomySnapshot>>,
    loading: bool,
    last_error: Option<String>,
}

impl EconomyManager {
    /// Creates an empty economy manager.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            snapshot: None,
            loading: false,
            last_error: None,
        }
    }

    /// Loads disk cache on startup and refreshes when missing or older than [`STARTUP_ECONOMY_MIN_AGE_SECS`].
    pub fn load_on_startup(
        &mut self,
        league: &str,
        worker_tx: &Sender<WorkerCommand>,
        app: &AppHandle<AppState>,
        overlay: &OverlayHandle<OverlayState>,
    ) {
        if let Ok(Some((json, _))) = StatsCacheStore::load_default()
            && let Err(err) = bargain_parser::install_runtime_stats_json(&json)
        {
            eprintln!("bargain_poe2 cached stats load warning: {err}");
        }
        self.load_cached_with_ttl(
            league,
            false,
            STARTUP_ECONOMY_MIN_AGE_SECS,
            worker_tx,
            app,
            overlay,
        );
    }

    /// Loads the disk cache for `league` if needed and triggers an async refresh when stale or forced.
    pub fn load_cached_and_maybe_refresh(
        &mut self,
        league: &str,
        force: bool,
        worker_tx: &Sender<WorkerCommand>,
        app: &AppHandle<AppState>,
        overlay: &OverlayHandle<OverlayState>,
    ) {
        self.load_cached_with_ttl(
            league,
            force,
            DEFAULT_ECONOMY_TTL_SECS,
            worker_tx,
            app,
            overlay,
        );
    }

    fn load_cached_with_ttl(
        &mut self,
        league: &str,
        force: bool,
        ttl_secs: u64,
        worker_tx: &Sender<WorkerCommand>,
        app: &AppHandle<AppState>,
        overlay: &OverlayHandle<OverlayState>,
    ) {
        let needs_disk_load = self
            .snapshot
            .as_ref()
            .is_none_or(|snap| !snap.league.eq_ignore_ascii_case(league.trim()));
        if needs_disk_load {
            match EconomyCacheStore::load_for_league(league) {
                Ok(Some(snap)) => {
                    self.snapshot = Some(Arc::new(snap));
                    self.last_error = None;
                }
                Ok(None) => {
                    self.snapshot = None;
                }
                Err(err) => {
                    eprintln!("bargain_poe2 economy cache load warning: {err}");
                    self.snapshot = None;
                }
            }
            self.push_snapshot(overlay);
        }

        let now = now_unix_secs();
        let should_refresh = force
            || self.snapshot.is_none()
            || self
                .snapshot
                .as_ref()
                .is_some_and(|s| s.is_stale(now, ttl_secs));

        if should_refresh && !self.loading {
            self.loading = true;
            self.push_status(app);
            let league_owned = league.to_owned();
            let tx = worker_tx.clone();
            thread::spawn(move || {
                let result = fetch_and_cache_economy(&league_owned, force);
                let _ = tx.send(WorkerCommand::EconomyRefreshed {
                    league: league_owned,
                    result: result.map(Box::new),
                });
            });
        } else {
            self.push_status(app);
        }
    }

    /// Applies the outcome of a background economy refresh.
    pub fn apply_refresh_result(
        &mut self,
        current_league: &str,
        league: &str,
        result: Result<EconomySnapshot, String>,
        app: &AppHandle<AppState>,
        overlay: &OverlayHandle<OverlayState>,
    ) {
        self.loading = false;
        match result {
            Ok(snap) => {
                self.last_error = None;
                if league.eq_ignore_ascii_case(current_league.trim()) {
                    self.snapshot = Some(Arc::new(snap));
                    self.push_snapshot(overlay);
                }
            }
            Err(err) => {
                eprintln!("bargain_poe2 economy refresh warning ({league}): {err}");
                self.last_error = Some(err);
            }
        }
        self.push_status(app);
    }

    /// Returns the cached economy snapshot for the current league, if loaded.
    #[must_use]
    pub fn snapshot(&self) -> Option<&EconomySnapshot> {
        self.snapshot.as_deref()
    }

    /// Returns a cheap `Arc` clone of the cached economy snapshot for UI views.
    #[must_use]
    pub fn snapshot_arc(&self) -> Option<Arc<EconomySnapshot>> {
        self.snapshot.clone()
    }

    fn push_snapshot(&self, overlay: &OverlayHandle<OverlayState>) {
        let snap = self.snapshot.clone();
        let prefetch = snap
            .as_deref()
            .map(crate::icon_cache::common_currency_icon_urls)
            .unwrap_or_default();
        let overlay_for_icons = overlay.clone();
        overlay.update(move |state, _| {
            state.economy_snapshot = snap;
            let missing = state.icons.claim_missing(prefetch);
            if !missing.is_empty() {
                crate::icon_cache::spawn_icon_fetch(missing, overlay_for_icons);
            }
        });
    }

    /// Looks up a parsed item in the current cached economy snapshot.
    #[must_use]
    pub fn lookup_item(&self, item: &ParsedItem) -> Option<EconomyEntry> {
        let snap = self.snapshot.as_ref()?;
        if item.rarity == Some(Rarity::Unique) {
            let name = item.name.as_deref()?;
            return snap.lookup(name, item.base_type.as_deref()).cloned();
        }
        if let Some(base) = item.base_type.as_deref()
            && let Some(entry) = snap.lookup(base, None)
        {
            return Some(entry.clone());
        }
        if let Some(name) = item.name.as_deref()
            && let Some(entry) = snap.lookup(name, None)
        {
            return Some(entry.clone());
        }
        None
    }

    /// Formats a human-readable cache summary for the Settings window.
    #[must_use]
    pub fn status_summary(&self) -> (String, bool) {
        if self.loading {
            if let Some(snap) = &self.snapshot {
                let age = EconomySnapshot::format_age(snap.updated_at_unix, now_unix_secs());
                return (
                    format!(
                        "Refreshing… ({} economy · {} uniques · last {age})",
                        snap.ninja_count, snap.scout_count
                    ),
                    true,
                );
            }
            return ("Refreshing poe.ninja & poe2scout…".to_owned(), true);
        }
        if let Some(snap) = &self.snapshot {
            let age = EconomySnapshot::format_age(snap.updated_at_unix, now_unix_secs());
            let mut text = format!(
                "{} economy · {} uniques · updated {age} (auto: start & 24h)",
                snap.ninja_count, snap.scout_count
            );
            if let Some(err) = &self.last_error {
                text.push_str(" (refresh failed: ");
                text.push_str(&err.chars().take(60).collect::<String>());
                text.push(')');
            }
            return (text, false);
        }
        if let Some(err) = &self.last_error {
            return (format!("Unavailable: {err}"), false);
        }
        ("Not loaded yet".to_owned(), false)
    }

    fn push_status(&self, app: &AppHandle<AppState>) {
        let (status, loading) = self.status_summary();
        app.update(move |state, _| {
            state.economy_loading = loading;
            state.economy_status = status;
        });
    }
}

/// Worker body: fetches `poe.ninja` + `poe2scout` economy data and persists the disk cache.
/// Also performs a best-effort refresh of GGG `/api/trade2/data/stats` when forced or stale.
fn fetch_and_cache_economy(league: &str, force_stats: bool) -> Result<EconomySnapshot, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|err| format!("tokio init: {err}"))?;
    let client = EconomyClient::new().map_err(|err| err.to_string())?;
    let snap = runtime
        .block_on(client.fetch_league_snapshot(league))
        .map_err(|err| err.to_string())?;
    if let Err(err) = EconomyCacheStore::save(&snap) {
        eprintln!("bargain_poe2 economy cache save warning: {err}");
    }
    maybe_refresh_stats_cache(&runtime, force_stats);
    Ok(snap)
}

fn maybe_refresh_stats_cache(runtime: &tokio::runtime::Runtime, force: bool) {
    let now = now_unix_secs();
    let needs_refresh = force
        || match StatsCacheStore::load_default() {
            Ok(Some((_, updated_at))) => {
                StatsCacheStore::is_stale(updated_at, now, DEFAULT_ECONOMY_TTL_SECS)
            }
            Ok(None) | Err(_) => true,
        };
    if !needs_refresh {
        return;
    }
    let creds = CredentialsStore::load_default()
        .ok()
        .flatten()
        .unwrap_or_default();
    let Ok(trade_client) = TradeClient::new(creds) else {
        return;
    };
    match runtime.block_on(trade_client.fetch_stats_json()) {
        Ok(json) => match bargain_parser::install_runtime_stats_json(&json) {
            Ok(_) => {
                if let Err(err) = StatsCacheStore::save(&json) {
                    eprintln!("bargain_poe2 stats cache save warning: {err}");
                }
            }
            Err(err) => {
                eprintln!("bargain_poe2 stats refresh parse warning: {err}");
            }
        },
        Err(err) => {
            eprintln!("bargain_poe2 stats refresh warning: {err}");
        }
    }
}

/// Computes a clamped monitor-local overlay rectangle for an explicit `(width, height)`.
#[must_use]
pub fn placement_rect_with_size(width: f32, height: f32) -> OverlayRect {
    let default_rect = OverlayRect {
        x: 120.0,
        y: 80.0,
        width,
        height,
    };
    let Ok(client) = HyprlandClient::from_env() else {
        return default_rect;
    };
    match (client.cursor_pos(), client.monitors()) {
        (Ok(cursor), Ok(monitors)) => placement_for_cursor(cursor, &monitors, width, height).1,
        _ => default_rect,
    }
}

/// Returns the logical pixel height of the monitor under the cursor (or focused/first monitor).
#[must_use]
pub fn current_monitor_logical_height() -> Option<f32> {
    let client = HyprlandClient::from_env().ok()?;
    let (cursor, monitors) = (client.cursor_pos().ok()?, client.monitors().ok()?);
    monitor_logical_height_for(cursor, &monitors)
}

fn monitor_logical_height_for(
    cursor: bargain_platform::CursorPos,
    monitors: &[bargain_platform::MonitorInfo],
) -> Option<f32> {
    monitors
        .iter()
        .find(|m| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "monitor coordinates and dimensions fit comfortably in f32 mantissa"
            )]
            {
                let (ox, oy, mw, mh) = (m.x as f32, m.y as f32, m.width as f32, m.height as f32);
                cursor.x >= ox && cursor.x < ox + mw && cursor.y >= oy && cursor.y < oy + mh
            }
        })
        .or_else(|| monitors.iter().find(|m| m.focused))
        .or_else(|| monitors.first())
        .map(|m| {
            let scale = if m.scale.is_finite() && m.scale > 0.0 {
                m.scale
            } else {
                1.0
            };
            #[allow(
                clippy::cast_precision_loss,
                reason = "monitor dimensions fit comfortably in f32 mantissa"
            )]
            {
                m.height as f32 / scale
            }
        })
}

/// Computes a clamped monitor-local rectangle sized dynamically for modifier count, economy card, and results panel.
#[must_use]
pub fn placement_rect_for_item(
    mod_count: Option<usize>,
    has_economy: bool,
    pure_economy: bool,
    with_outcome: bool,
) -> OverlayRect {
    let height_for = |mon_h: Option<f32>| match mod_count {
        None => OVERLAY_HEIGHT,
        Some(n) if with_outcome && !pure_economy => popup_height_for_mods(n, has_economy, mon_h),
        Some(n) => compact_popup_height(n, has_economy, pure_economy, mon_h),
    };
    let default_rect = OverlayRect {
        x: 120.0,
        y: 80.0,
        width: OVERLAY_WIDTH,
        height: height_for(None),
    };
    let Ok(client) = HyprlandClient::from_env() else {
        return default_rect;
    };
    let (Ok(cursor), Ok(monitors)) = (client.cursor_pos(), client.monitors()) else {
        return default_rect;
    };
    let mon_logical_h = monitor_logical_height_for(cursor, &monitors);
    let height = height_for(mon_logical_h);
    placement_for_cursor(cursor, &monitors, OVERLAY_WIDTH, height).1
}

const COPY_TIMEOUT: Duration = Duration::from_millis(450);
const COPY_POLL_INTERVAL: Duration = Duration::from_millis(12);

/// Resolves active window focus, Gamescope bridge target, and initial overlay rectangle.
#[must_use]
pub fn resolve_context(
    poe2_log_focused: Option<bool>,
) -> (String, ClipboardTarget, OverlayRect, bool, String) {
    let default_rect = OverlayRect {
        x: 120.0,
        y: 80.0,
        width: OVERLAY_WIDTH,
        height: OVERLAY_HEIGHT,
    };

    if matches!(detect_compositor(), CompositorKind::LayerShellGeneric) {
        let focused = poe2_log_focused.unwrap_or(true);
        let active_label = if focused {
            "generic-wayland (layer-shell)"
        } else {
            "unfocused (Client.txt)"
        };
        return (
            "HostWayland (generic layer-shell)".into(),
            ClipboardTarget::HostWayland,
            default_rect,
            focused,
            active_label.into(),
        );
    }

    let Ok(client) = HyprlandClient::from_env() else {
        return (
            "HostWayland (no Hyprland IPC)".into(),
            ClipboardTarget::HostWayland,
            default_rect,
            poe2_log_focused.unwrap_or(false),
            "unknown".into(),
        );
    };

    let rect = match (client.cursor_pos(), client.monitors()) {
        (Ok(cursor), Ok(monitors)) => {
            placement_for_cursor(cursor, &monitors, OVERLAY_WIDTH, OVERLAY_HEIGHT).1
        }
        _ => default_rect,
    };

    let Ok(Some(win)) = client.active_window() else {
        return (
            "HostWayland (no active window)".into(),
            ClipboardTarget::HostWayland,
            rect,
            false,
            "none".into(),
        );
    };

    let active_class = win.class.clone();
    if let Ok(pid) = u32::try_from(win.pid)
        && let Ok(Some(gs)) = detect_gamescope(pid)
        && let Some(display) = gs.inner_display
    {
        let focused = is_poe2_window(&win) || gs.poe2_pid.is_some();
        return (
            format!(
                "GamescopeX11 ({display}, gs_pid={}, headless={})",
                gs.gamescope_pid, gs.headless
            ),
            ClipboardTarget::GamescopeX11 { display },
            rect,
            focused,
            active_class,
        );
    }

    let poe2_focused = is_poe2_window(&win);
    let mode = if win.xwayland { "XWayland" } else { "Wayland" };
    (
        format!("HostWayland ({mode}, class={})", win.class),
        ClipboardTarget::HostWayland,
        rect,
        poe2_focused,
        active_class,
    )
}

/// Sends `Ctrl+C` via `/dev/uinput` and reads the copied PoE 2 item text using the sentinel bridge.
///
/// # Errors
/// Returns [`PlatformError`] if `/dev/uinput` or clipboard access fails or times out.
pub fn perform_copy(
    injector: &mut Option<UinputInjector>,
    target: &ClipboardTarget,
    held_modifiers: &[ModifierKey],
    restore_clipboard: bool,
) -> Result<String, PlatformError> {
    if injector.is_none() {
        *injector = Some(UinputInjector::new()?);
    }
    let Some(dev) = injector.as_mut() else {
        return Err(PlatformError::UinputIo("virtual keyboard missing".into()));
    };

    match target {
        ClipboardTarget::HostWayland => {
            let mut clip = WaylandClipboard::new()?;
            copy_item_with_sentinel(
                &mut clip,
                || dev.send_advanced_copy(held_modifiers, CopyTiming::default(), false),
                COPY_TIMEOUT,
                COPY_POLL_INTERVAL,
                restore_clipboard,
            )
            .map(|out| out.text)
        }
        ClipboardTarget::GamescopeX11 { display } => {
            let mut clip = X11Clipboard::new(display.clone());
            copy_item_with_sentinel(
                &mut clip,
                || dev.send_advanced_copy(held_modifiers, CopyTiming::default(), false),
                COPY_TIMEOUT,
                COPY_POLL_INTERVAL,
                restore_clipboard,
            )
            .map(|out| out.text)
        }
    }
}

/// Worker body: sends a user-initiated hideout travel request and posts status back to the overlay.
pub fn handle_travel_to_hideout(
    listing_id: String,
    hideout_token: &str,
    browser_url: &str,
    trade_client: Option<&bargain_trade::TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &rune::OverlayHandle<crate::state::OverlayState>,
) {
    let Some(client) = trade_client else {
        overlay.update(move |state, _| {
            state.on_travel_result(&listing_id, Err("Trade client unavailable".into()));
        });
        return;
    };
    let result = runtime
        .block_on(client.travel_to_hideout(hideout_token, Some(browser_url)))
        .map_err(|err| match err {
            bargain_trade::TradeError::SessionExpired => {
                "Session expired — paste cURL in Settings".into()
            }
            bargain_trade::TradeError::CloudflareChallenge { .. } => {
                "Cloudflare check required — paste cURL".into()
            }
            bargain_trade::TradeError::RateLimited {
                retry_after_secs, ..
            } => format!("Rate limited ({retry_after_secs}s)"),
            other => other.to_string(),
        });
    overlay.update(move |state, _| {
        state.on_travel_result(&listing_id, result);
    });
}
