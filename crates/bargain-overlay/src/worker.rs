//! Background worker loops for IPC triggers, uinput copy, parsing, `trade2` API, and settings.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use bargain_parser::{ClientLogEvent, parse_client_log_line, parse_item_default};
use bargain_platform::{
    AppSettings, ClientLogTailer, ClipboardBackend, EvdevHotkeyListener, HotkeyConfig, HotkeyEvent,
    HyprlandHotkeyManager, ModifierKey, OverlayRect, PlatformError, SettingsStore, TriggerCommand,
    TriggerServer, UinputInjector, WaylandClipboard, looks_like_poe2_item,
};
use bargain_trade::{
    CredentialsStore, DEFAULT_ECONOMY_TTL_SECS, EconomySnapshot, TradeClient, TradeCredentials,
    TradeError, TradeSearchRequest, parse_curl_credentials, trade2_browser_url_with_query,
};
use rune::{AppHandle, OverlayHandle, OverlayPlacement, Tray};

use crate::economy_worker::{
    EconomyManager, handle_travel_to_hideout, perform_copy, placement_rect_for_item,
    placement_rect_with_size, resolve_context,
};
use crate::popup_view::{TOAST_HEIGHT, TOAST_WIDTH};
use crate::state::{
    ActiveCheck, AppState, OverlayState, PreferencePatch, PriceCheckPhase, SearchOutcome,
    WhisperNotice, apply_preference_patch, sample_demo_active,
};
use crate::tray::build_tray_menu;

pub const OVERLAY_WIDTH: f32 = 520.0;
pub const OVERLAY_HEIGHT: f32 = 684.0;

const HOTKEY_POLL_INTERVAL: Duration = Duration::from_millis(12);
const LOG_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_RECENT_WHISPERS: usize = 5;

/// Origin of a price-check trigger for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSource {
    HyprlandBind,
    Evdev,
    UnixSocket,
    Portal,
    Tray,
}

/// Whether a price-check trigger should close on key release (hold) or stay open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerMode {
    Hold,
    Locked,
}

/// Messages processed by the background price-check and trade worker thread.
pub enum WorkerCommand {
    PriceCheck {
        source: TriggerSource,
        mode: TriggerMode,
        held_modifiers: Vec<ModifierKey>,
    },
    PriceCheckHoldRelease,
    OpenSettings,
    UpdateHotkeys {
        hotkey_hold: Option<String>,
        hotkey_locked: Option<String>,
        hotkey_settings: Option<String>,
        hotkey_backend: String,
    },
    UpdatePreferences(Box<PreferencePatch>),
    CancelPendingSearch,
    ReschedulePendingSearch(u64),
    SearchItem {
        seq: u64,
        league: String,
        request: Box<TradeSearchRequest>,
    },
    TravelToHideout {
        listing_id: String,
        hideout_token: String,
        browser_url: String,
    },
    SaveSettings {
        settings: Box<AppSettings>,
        credentials: TradeCredentials,
    },
    FetchLeagues {
        open_picker: bool,
    },
    RefreshEconomy {
        force: bool,
    },
    EconomyRefreshed {
        league: String,
        result: Result<Box<EconomySnapshot>, String>,
    },
    ImportCurlFromClipboard {
        retry_overlay_search: bool,
    },
    ReloadCredentials,
    CopyText(String),
    ClientLog(ClientLogEvent),
    ShowDemo,
    ToggleOverlay,
    Quit,
}

/// Runtime context passed into the background price-check worker thread.
pub struct WorkerContext {
    pub overlay: OverlayHandle<OverlayState>,
    pub app: AppHandle<AppState>,
    pub worker_tx: Sender<WorkerCommand>,
    pub tray: Option<Tray>,
    pub log_path_tx: Sender<Option<PathBuf>>,
    pub hotkey_cfg_tx: Option<Sender<HotkeyConfig>>,
    pub hyprland_hotkeys: Option<HyprlandHotkeyManager>,
    pub initial_settings: AppSettings,
    pub initial_credentials: TradeCredentials,
    pub allow_unfocused: bool,
}

/// Worker body: accepts commands on the local Unix trigger socket and forwards them.
pub fn run_trigger_server(
    server: &TriggerServer,
    worker_tx: &Sender<WorkerCommand>,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
) {
    loop {
        match server.accept_command() {
            Ok(TriggerCommand::PriceCheck) => {
                if worker_tx
                    .send(WorkerCommand::PriceCheck {
                        source: TriggerSource::UnixSocket,
                        mode: TriggerMode::Locked,
                        held_modifiers: Vec::new(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Ok(TriggerCommand::PriceCheckHold) => {
                if worker_tx
                    .send(WorkerCommand::PriceCheck {
                        source: TriggerSource::HyprlandBind,
                        mode: TriggerMode::Hold,
                        held_modifiers: Vec::new(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Ok(TriggerCommand::PriceCheckHoldRelease) => {
                // Hide immediately on the UI thread even if an HTTP search is in flight.
                overlay.update(|state, _| {
                    let _ = state.release_hold();
                });
                if worker_tx
                    .send(WorkerCommand::PriceCheckHoldRelease)
                    .is_err()
                {
                    break;
                }
            }
            Ok(TriggerCommand::PriceCheckLocked) => {
                if worker_tx
                    .send(WorkerCommand::PriceCheck {
                        source: TriggerSource::HyprlandBind,
                        mode: TriggerMode::Locked,
                        held_modifiers: Vec::new(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            Ok(TriggerCommand::ToggleOverlay) => {
                if worker_tx.send(WorkerCommand::ToggleOverlay).is_err() {
                    break;
                }
            }
            Ok(TriggerCommand::Settings) => {
                if worker_tx.send(WorkerCommand::OpenSettings).is_err() {
                    break;
                }
            }
            Ok(TriggerCommand::ReloadCredentials) => {
                if worker_tx.send(WorkerCommand::ReloadCredentials).is_err() {
                    break;
                }
            }
            Ok(TriggerCommand::Ping) => {}
            Ok(TriggerCommand::Quit) => {
                let _ = worker_tx.send(WorkerCommand::Quit);
                app.quit();
                break;
            }
            Err(err) => {
                eprintln!("bargain_poe2 trigger server: {err}");
            }
        }
    }
}

/// Worker body: passively watches keyboard `evdev` nodes for configured global hotkeys.
pub fn run_evdev_hotkey_watcher(
    initial_config: HotkeyConfig,
    cfg_rx: &Receiver<HotkeyConfig>,
    worker_tx: &Sender<WorkerCommand>,
) {
    let mut listener = match EvdevHotkeyListener::open(initial_config) {
        Ok(opened) => opened,
        Err(err) => {
            eprintln!("bargain_poe2 evdev hotkey listener unavailable: {err}");
            return;
        }
    };
    eprintln!(
        "bargain_poe2 evdev hotkey listener active ({} keyboard device(s))",
        listener.device_count()
    );

    loop {
        for event in listener.poll_events() {
            if !forward_hotkey_event(event, worker_tx) {
                return;
            }
        }

        match cfg_rx.recv_timeout(HOTKEY_POLL_INTERVAL) {
            Ok(next_config) => {
                if let Some(release_event) = listener.set_config(next_config)
                    && !forward_hotkey_event(release_event, worker_tx)
                {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn forward_hotkey_event(event: HotkeyEvent, worker_tx: &Sender<WorkerCommand>) -> bool {
    let cmd = match event {
        HotkeyEvent::PriceCheckHoldPressed { held_modifiers } => WorkerCommand::PriceCheck {
            source: TriggerSource::Evdev,
            mode: TriggerMode::Hold,
            held_modifiers,
        },
        HotkeyEvent::PriceCheckHoldReleased => WorkerCommand::PriceCheckHoldRelease,
        HotkeyEvent::PriceCheckLocked { held_modifiers } => WorkerCommand::PriceCheck {
            source: TriggerSource::Evdev,
            mode: TriggerMode::Locked,
            held_modifiers,
        },
        HotkeyEvent::OpenSettings => WorkerCommand::OpenSettings,
    };
    worker_tx.send(cmd).is_ok()
}

/// Worker body: incrementally tails PoE 2's `Client.txt` and forwards parsed events.
pub fn run_client_log_watcher(
    initial_path: Option<PathBuf>,
    path_rx: &Receiver<Option<PathBuf>>,
    worker_tx: &Sender<WorkerCommand>,
) {
    let mut watched_path = initial_path;
    let mut tailer: Option<ClientLogTailer> = None;
    let mut warned_path: Option<PathBuf> = None;

    loop {
        if tailer.is_none()
            && let Some(path) = &watched_path
        {
            match ClientLogTailer::open_at_end(path) {
                Ok(opened) => {
                    tailer = Some(opened);
                    warned_path = None;
                }
                Err(err) => {
                    if warned_path.as_ref() != Some(path) {
                        eprintln!("bargain_poe2 Client.txt watch warning: {err}");
                        warned_path = Some(path.clone());
                    }
                }
            }
        }

        if let Some(active) = tailer.as_mut() {
            match active.poll_lines() {
                Ok(lines) => {
                    for line in lines {
                        if let Some(event) = parse_client_log_line(&line)
                            && worker_tx.send(WorkerCommand::ClientLog(event)).is_err()
                        {
                            return;
                        }
                    }
                }
                Err(err) => {
                    eprintln!("bargain_poe2 Client.txt poll warning: {err}");
                    tailer = None;
                }
            }
        }

        match path_rx.recv_timeout(LOG_POLL_INTERVAL) {
            Ok(next_path) => {
                if next_path != watched_path {
                    watched_path = next_path;
                    tailer = None;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Worker body: executes Hyprland queries, uinput copy, `trade2` requests, and settings I/O.
#[allow(
    clippy::too_many_lines,
    reason = "worker loop multiplexes pending search, toast auto-dismiss, and command dispatch"
)]
pub fn run_price_check_worker(rx: &Receiver<WorkerCommand>, ctx: WorkerContext) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("bargain_poe2 tokio runtime init failed: {err}");
            return;
        }
    };

    let mut injector = match UinputInjector::new() {
        Ok(dev) => Some(dev),
        Err(err) => {
            eprintln!("bargain_poe2 uinput pre-init failed: {err}");
            None
        }
    };

    let WorkerContext {
        overlay,
        app,
        worker_tx,
        tray,
        log_path_tx,
        hotkey_cfg_tx,
        mut hyprland_hotkeys,
        initial_settings,
        initial_credentials,
        allow_unfocused,
    } = ctx;

    let mut settings = initial_settings;
    let mut credentials = initial_credentials.clone();
    let mut trade_client = build_trade_client(initial_credentials);
    let mut economy = EconomyManager::new();
    economy.load_on_startup(&settings.league, &worker_tx, &app);
    let mut visible = false;
    let mut next_seq: u64 = 1;
    let mut poe2_log_focused: Option<bool> = None;
    let mut pending_search: Option<(Instant, u64)> = None;
    let mut auto_dismiss: Option<(Instant, u64)> = None;
    let mut next_economy_sync = Instant::now() + Duration::from_secs(DEFAULT_ECONOMY_TTL_SECS);

    loop {
        let (deadline, timer) = pick_next_timer(pending_search, auto_dismiss, next_economy_sync);
        let remaining = deadline.saturating_duration_since(Instant::now());
        let next_cmd = match rx.recv_timeout(remaining) {
            Ok(cmd) => cmd,
            Err(RecvTimeoutError::Timeout) => {
                match timer {
                    NextTimer::PendingSearch(seq) => {
                        pending_search = None;
                        overlay.update(move |state, _| state.trigger_pending_search(seq));
                    }
                    NextTimer::AutoDismiss(seq) => {
                        auto_dismiss = None;
                        overlay.update(move |state, _| state.dismiss_if_no_item(seq));
                    }
                    NextTimer::EconomySync => {
                        next_economy_sync =
                            Instant::now() + Duration::from_secs(DEFAULT_ECONOMY_TTL_SECS);
                        economy.load_cached_and_maybe_refresh(
                            &settings.league,
                            true,
                            &worker_tx,
                            &app,
                        );
                    }
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };

        if matches!(next_cmd, WorkerCommand::Quit) {
            app.quit();
            break;
        }
        dispatch_command(
            next_cmd,
            &mut settings,
            &mut credentials,
            &mut trade_client,
            &mut economy,
            &mut injector,
            &runtime,
            &overlay,
            &app,
            &worker_tx,
            tray.as_ref(),
            &log_path_tx,
            hotkey_cfg_tx.as_ref(),
            hyprland_hotkeys.as_mut(),
            allow_unfocused,
            &mut visible,
            &mut next_seq,
            &mut poe2_log_focused,
            &mut pending_search,
            &mut auto_dismiss,
            &mut next_economy_sync,
        );
    }
}

enum NextTimer {
    PendingSearch(u64),
    AutoDismiss(u64),
    EconomySync,
}

fn pick_next_timer(
    pending_search: Option<(Instant, u64)>,
    auto_dismiss: Option<(Instant, u64)>,
    next_economy_sync: Instant,
) -> (Instant, NextTimer) {
    let mut best = (next_economy_sync, NextTimer::EconomySync);
    if let Some((d, seq)) = pending_search
        && d < best.0
    {
        best = (d, NextTimer::PendingSearch(seq));
    }
    if let Some((d, seq)) = auto_dismiss
        && d < best.0
    {
        best = (d, NextTimer::AutoDismiss(seq));
    }
    best
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "worker dispatcher borrows loop-local runtime state directly without wrapper allocation"
)]
fn dispatch_command(
    cmd: WorkerCommand,
    settings: &mut AppSettings,
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    economy: &mut EconomyManager,
    injector: &mut Option<UinputInjector>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
    worker_tx: &Sender<WorkerCommand>,
    tray: Option<&Tray>,
    log_path_tx: &Sender<Option<PathBuf>>,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
    allow_unfocused: bool,
    visible: &mut bool,
    next_seq: &mut u64,
    poe2_log_focused: &mut Option<bool>,
    pending_search: &mut Option<(Instant, u64)>,
    auto_dismiss: &mut Option<(Instant, u64)>,
    next_economy_sync: &mut Instant,
) {
    match cmd {
        WorkerCommand::Quit => {}
        WorkerCommand::CancelPendingSearch => {
            *pending_search = None;
        }
        WorkerCommand::ReschedulePendingSearch(seq) => {
            if pending_search.is_some_and(|(_, active_seq)| active_seq == seq) {
                *pending_search = Some((
                    Instant::now() + Duration::from_millis(settings.auto_search_delay_ms),
                    seq,
                ));
            }
        }
        WorkerCommand::RefreshEconomy { force } => {
            if force {
                *next_economy_sync = Instant::now() + Duration::from_secs(DEFAULT_ECONOMY_TTL_SECS);
            }
            economy.load_cached_and_maybe_refresh(&settings.league, force, worker_tx, app);
        }
        WorkerCommand::EconomyRefreshed { league, result } => {
            economy.apply_refresh_result(&settings.league, &league, result.map(|b| *b), app);
        }
        WorkerCommand::ShowDemo => {
            *auto_dismiss = None;
            *visible = true;
            let demo = sample_demo_active(&settings.league, &settings.listing_status);
            let rect = placement_rect_for_item(Some(demo.mods.len()), false, false);
            overlay.set_placement(Some(to_placement(rect)));
            let seq = *next_seq;
            overlay.update(move |state, _| {
                state.request_seq = seq;
                state.hold_active = false;
                state.hold_pinned = false;
                state.popup_height = rect.height;
                state.phase = PriceCheckPhase::Active(Box::new(demo));
                state.enable_outside(OVERLAY_WIDTH, rect.height);
            });
            overlay.show();
        }
        WorkerCommand::ToggleOverlay => {
            *auto_dismiss = None;
            handle_toggle_overlay(visible, settings, overlay);
        }
        WorkerCommand::OpenSettings => {
            overlay.update(|state, _| state.release_keys());
            app.open();
        }
        WorkerCommand::PriceCheckHoldRelease => {
            *pending_search = None;
            overlay.update(|state, _| {
                let _ = state.release_hold();
            });
            *visible = false;
        }
        WorkerCommand::UpdateHotkeys {
            hotkey_hold,
            hotkey_locked,
            hotkey_settings,
            hotkey_backend,
        } => {
            handle_update_hotkeys(
                hotkey_hold,
                hotkey_locked,
                hotkey_settings,
                hotkey_backend,
                settings,
                hotkey_cfg_tx,
                hyprland_hotkeys,
                app,
            );
        }
        WorkerCommand::UpdatePreferences(patch) => {
            let prev_league = settings.league.clone();
            handle_update_preferences(*patch, settings, tray, app);
            if !settings.league.eq_ignore_ascii_case(&prev_league) {
                economy.load_cached_and_maybe_refresh(&settings.league, false, worker_tx, app);
            }
        }
        WorkerCommand::PriceCheck {
            source,
            mode,
            held_modifiers,
        } => {
            *pending_search = None;
            *auto_dismiss = None;
            *next_seq = next_seq.wrapping_add(1);
            let shown = handle_price_check(
                source,
                mode,
                &held_modifiers,
                *next_seq,
                injector,
                settings,
                trade_client.as_ref(),
                economy,
                runtime,
                overlay,
                allow_unfocused,
                *poe2_log_focused,
                pending_search,
                auto_dismiss,
            );
            if shown {
                *visible = true;
            }
        }
        WorkerCommand::SearchItem {
            seq,
            league,
            request,
        } => {
            *pending_search = None;
            *auto_dismiss = None;
            *next_seq = (*next_seq).max(seq);
            let rect = placement_rect_for_item(Some(0), true, false);
            overlay.update(move |state, _| {
                if state.popup_height < 480.0 {
                    state.popup_height = rect.height;
                    if let Some(handle) = &state.overlay {
                        handle.set_placement(Some(to_placement(rect)));
                        state.enable_outside(OVERLAY_WIDTH, rect.height);
                    }
                }
            });
            execute_search_update(
                seq,
                &league,
                &request,
                settings.max_fetch_listings,
                Some(settings.primary_currency.as_str()),
                trade_client.as_ref(),
                runtime,
                overlay,
            );
        }
        WorkerCommand::SaveSettings {
            settings: new_settings,
            credentials: new_credentials,
        } => {
            let prev_league = settings.league.clone();
            handle_save_settings(
                *new_settings,
                new_credentials,
                settings,
                credentials,
                trade_client,
                tray,
                log_path_tx,
                hotkey_cfg_tx,
                hyprland_hotkeys,
                app,
            );
            let has_sess = credentials
                .poesessid
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            overlay.update(move |s, _| s.has_poesessid = has_sess);
            if !settings.league.eq_ignore_ascii_case(&prev_league) {
                economy.load_cached_and_maybe_refresh(&settings.league, false, worker_tx, app);
            }
        }
        WorkerCommand::FetchLeagues { open_picker } => {
            handle_fetch_leagues(trade_client.as_ref(), runtime, app, open_picker);
        }
        WorkerCommand::ImportCurlFromClipboard {
            retry_overlay_search,
        } => {
            handle_import_curl(
                retry_overlay_search,
                settings,
                credentials,
                trade_client,
                runtime,
                overlay,
                app,
            );
        }
        WorkerCommand::CopyText(text) => {
            handle_copy_text(&text);
        }
        WorkerCommand::TravelToHideout {
            listing_id,
            hideout_token,
            browser_url,
        } => {
            handle_travel_to_hideout(
                listing_id,
                &hideout_token,
                &browser_url,
                trade_client.as_ref(),
                runtime,
                overlay,
            );
        }
        WorkerCommand::ReloadCredentials => {
            crate::native_host::handle_reload_credentials(credentials, trade_client, overlay, app);
        }
        WorkerCommand::ClientLog(event) => {
            handle_client_log(event, settings, tray, overlay, app, poe2_log_focused);
        }
    }
}

fn handle_toggle_overlay(
    visible: &mut bool,
    settings: &AppSettings,
    overlay: &OverlayHandle<OverlayState>,
) {
    *visible = !*visible;
    if *visible {
        let demo = sample_demo_active(&settings.league, &settings.listing_status);
        let rect = placement_rect_for_item(Some(demo.mods.len()), false, false);
        overlay.set_placement(Some(to_placement(rect)));
        overlay.update(move |state, _| {
            if matches!(state.phase, PriceCheckPhase::Hidden) {
                state.popup_height = rect.height;
                state.phase = PriceCheckPhase::Active(Box::new(demo));
                state.enable_outside(OVERLAY_WIDTH, rect.height);
            }
        });
        overlay.show();
    } else {
        overlay.update(|state, _| state.dismiss());
    }
}

fn handle_import_curl(
    retry_overlay_search: bool,
    settings: &AppSettings,
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
) {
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

    handle_fetch_leagues(trade_client.as_ref(), runtime, app, false);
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
            if let PriceCheckPhase::Active(active) = &mut state.phase {
                let browser_url = active.outcome.browser_url().to_owned();
                active.outcome = SearchOutcome::Failed {
                    message,
                    browser_url,
                };
            }
        });
    }
}

fn handle_copy_text(text: &str) {
    match WaylandClipboard::new().and_then(|mut clip| clip.write_text(text)) {
        Ok(()) => {}
        Err(err) => {
            eprintln!("bargain_poe2 clipboard copy failed: {err}");
        }
    }
}

fn handle_client_log(
    event: ClientLogEvent,
    settings: &AppSettings,
    tray: Option<&Tray>,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
    poe2_log_focused: &mut Option<bool>,
) {
    match event {
        ClientLogEvent::WindowFocusGained => *poe2_log_focused = Some(true),
        ClientLogEvent::WindowFocusLost => *poe2_log_focused = Some(false),
        ClientLogEvent::AreaEntered { area } => {
            if let Some(tray_handle) = tray {
                tray_handle.set_tooltip(format!("bargain_poe2 ({} · {area})", settings.league));
            }
            app.update(move |state, _| {
                state.current_zone = Some(area);
            });
        }
        ClientLogEvent::IncomingWhisper { from, message } => {
            let notice = WhisperNotice {
                sender: from,
                message,
            };
            let for_overlay = notice.clone();
            overlay.update(move |state, _| {
                state.recent_whisper = Some(for_overlay);
            });
            app.update(move |state, _| {
                state.recent_whispers.insert(0, notice);
                state.recent_whispers.truncate(MAX_RECENT_WHISPERS);
            });
        }
        ClientLogEvent::OutgoingWhisper { .. } => {}
    }
}

fn build_trade_client(credentials: TradeCredentials) -> Option<TradeClient> {
    match TradeClient::new(credentials) {
        Ok(client) => Some(client),
        Err(err) => {
            eprintln!("bargain_poe2 trade client init failed: {err}");
            None
        }
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "hotkey update borrows settings, optional evdev/hyprland managers, and app handle"
)]
fn handle_update_hotkeys(
    hotkey_hold: Option<String>,
    hotkey_locked: Option<String>,
    hotkey_settings: Option<String>,
    hotkey_backend: String,
    settings: &mut AppSettings,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
    app: &AppHandle<AppState>,
) {
    let backend_changed = settings.hotkey_backend != hotkey_backend;
    let updated = AppSettings {
        hotkey_hold,
        hotkey_locked,
        hotkey_settings,
        hotkey_backend,
        ..settings.clone()
    }
    .sanitized();

    if let Err(err) = SettingsStore::save_default(&updated) {
        let msg = format!("Failed to save shortcuts: {err}");
        app.update(move |state, _| {
            state.status_message = Some((msg, true));
        });
        return;
    }

    *settings = updated;
    let (live_reloaded, reload_err) = reload_hotkeys(settings, hotkey_cfg_tx, hyprland_hotkeys);

    let (status_text, is_error) = if let Some(err) = reload_err {
        (format!("Shortcuts saved, but reload failed: {err}"), true)
    } else if backend_changed {
        (
            "Shortcut backend saved — restart bargain_poe2 to switch backends.".to_owned(),
            false,
        )
    } else if live_reloaded {
        ("Shortcuts updated and active.".to_owned(), false)
    } else {
        (
            "Shortcuts saved — restart bargain_poe2 for portal shortcuts to update.".to_owned(),
            false,
        )
    };
    app.update(move |state, _| {
        state.status_message = Some((status_text, is_error));
    });
}

fn reload_hotkeys(
    settings: &AppSettings,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
) -> (bool, Option<PlatformError>) {
    if let Some(mgr) = hyprland_hotkeys {
        return match mgr.apply_settings(settings) {
            Ok(_) => (true, None),
            Err(err) => (false, Some(err)),
        };
    }
    if let Some(tx) = hotkey_cfg_tx {
        return (tx.send(HotkeyConfig::from_settings(settings)).is_ok(), None);
    }
    (false, None)
}

fn handle_update_preferences(
    patch: PreferencePatch,
    settings: &mut AppSettings,
    tray: Option<&Tray>,
    app: &AppHandle<AppState>,
) {
    let (updated, league_changed) = apply_preference_patch(patch, settings);

    if let Err(err) = SettingsStore::save_default(&updated) {
        let msg = format!("Failed to save settings: {err}");
        app.update(move |state, _| {
            state.status_message = Some((msg, true));
        });
        return;
    }

    *settings = updated;
    if let Some(tray_handle) = tray {
        tray_handle.set_menu(build_tray_menu(&settings.league));
        tray_handle.set_tooltip(format!("bargain_poe2 ({})", settings.league));
    }

    let message = if league_changed {
        format!("Active league: \"{}\" (saved).", settings.league)
    } else {
        "Settings saved.".to_owned()
    };
    app.update(move |state, _| {
        state.status_message = Some((message, false));
    });
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "worker handler borrows runtime, client, economy, overlay, and settings directly without wrapper allocation"
)]
fn handle_price_check(
    source: TriggerSource,
    mode: TriggerMode,
    held_modifiers: &[ModifierKey],
    seq: u64,
    injector: &mut Option<UinputInjector>,
    settings: &AppSettings,
    trade_client: Option<&TradeClient>,
    economy: &EconomyManager,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    allow_unfocused: bool,
    poe2_log_focused: Option<bool>,
    pending_search: &mut Option<(Instant, u64)>,
    auto_dismiss: &mut Option<(Instant, u64)>,
) -> bool {
    let started = Instant::now();
    let (target_label, clipboard_target, rect, poe2_focused, active_class) =
        resolve_context(poe2_log_focused);

    let from_clipboard_directly = source == TriggerSource::Tray;
    if !from_clipboard_directly && !poe2_focused && !allow_unfocused {
        if matches!(source, TriggerSource::Evdev | TriggerSource::HyprlandBind) {
            return false;
        }
        let latency_ms = started.elapsed().as_millis();
        eprintln!(
            "price-check skipped: GameNotFocused active_class={active_class} latency_ms={latency_ms} source={source:?}"
        );
        overlay.set_placement(Some(to_placement(rect)));
        overlay.update(move |state, _| {
            state.request_seq = seq;
            state.hold_active = false;
            state.hold_pinned = false;
            state.phase = PriceCheckPhase::GameNotFocused { active_class };
            state.enable_outside(rect.width, rect.height);
        });
        overlay.show();
        return true;
    }

    let is_hold = matches!(mode, TriggerMode::Hold) && !from_clipboard_directly;
    overlay.update(move |state, _| {
        state.request_seq = seq;
        state.hold_active = is_hold;
        state.hold_pinned = false;
        state.phase = PriceCheckPhase::Hidden;
        if let Some(handle) = &state.overlay {
            handle.set_outside(None);
            handle.hide();
        }
    });

    let (copy_result, effective_target) = if from_clipboard_directly {
        (read_item_from_clipboard(), "Clipboard".to_owned())
    } else {
        (
            perform_copy(
                injector,
                &clipboard_target,
                held_modifiers,
                settings.restore_clipboard,
            ),
            target_label,
        )
    };
    let copy_ms = started.elapsed().as_millis();

    let raw_text = match copy_result {
        Ok(text) => text,
        Err(err) => {
            show_copy_failure(
                overlay,
                seq,
                &err,
                &effective_target,
                copy_ms,
                from_clipboard_directly,
                auto_dismiss,
            );
            return true;
        }
    };

    let item = match parse_item_default(&raw_text) {
        Ok(parsed) => parsed,
        Err(err) => {
            let rect = placement_rect_with_size(TOAST_WIDTH, TOAST_HEIGHT);
            overlay.set_placement(Some(to_placement(rect)));
            *auto_dismiss = Some((Instant::now() + Duration::from_millis(1800), seq));
            show_phase_for_seq(
                overlay,
                seq,
                PriceCheckPhase::NoItem {
                    detail: format!("Parse error: {err}"),
                },
            );
            return true;
        }
    };

    let economy_entry = economy.lookup_item(&item);
    let has_economy = economy_entry.is_some();
    let pure_economy = (has_economy
        && item.modifiers.is_empty()
        && item.rarity != Some(bargain_parser::Rarity::Unique))
        || (item.rarity == Some(bargain_parser::Rarity::Currency) && item.modifiers.is_empty());
    let active = ActiveCheck::new(
        item,
        raw_text,
        settings.league.clone(),
        copy_ms,
        settings.effective_min_tolerance(),
        &settings.listing_status,
        settings.primary_currency.clone(),
        bargain_parser::PreselectMode::from_str_lossy(&settings.preselect_mode),
        economy_entry,
    );
    let sized_rect = placement_rect_for_item(Some(active.mods.len()), has_economy, pure_economy);
    overlay.set_placement(Some(to_placement(sized_rect)));
    dispatch_active_check(
        seq,
        active,
        sized_rect.height,
        pure_economy,
        settings,
        trade_client,
        runtime,
        overlay,
        pending_search,
    );
    true
}

#[allow(
    clippy::too_many_arguments,
    reason = "dispatcher forwards popup height and runtime references without wrapper allocation"
)]
fn dispatch_active_check(
    seq: u64,
    mut active: ActiveCheck,
    popup_height: f32,
    pure_economy: bool,
    settings: &AppSettings,
    trade_client: Option<&TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    pending_search: &mut Option<(Instant, u64)>,
) {
    let request = active.build_request();
    let league = settings.league.clone();
    let browser_url = active.outcome.browser_url().to_owned();

    if pure_economy || settings.auto_search_mode == "manual" {
        active.outcome = SearchOutcome::ManualReady { browser_url };
        show_phase_for_seq_with_height(
            overlay,
            seq,
            PriceCheckPhase::Active(Box::new(active)),
            Some(popup_height),
        );
        return;
    }

    if settings.auto_search_mode == "delay" {
        let delay_ms = settings.auto_search_delay_ms;
        active.outcome = SearchOutcome::Waiting {
            delay_ms,
            browser_url,
        };
        show_phase_for_seq_with_height(
            overlay,
            seq,
            PriceCheckPhase::Active(Box::new(active)),
            Some(popup_height),
        );
        *pending_search = Some((Instant::now() + Duration::from_millis(delay_ms), seq));
    } else {
        show_phase_for_seq_with_height(
            overlay,
            seq,
            PriceCheckPhase::Active(Box::new(active)),
            Some(popup_height),
        );
        execute_search_update(
            seq,
            &league,
            &request,
            settings.max_fetch_listings,
            Some(settings.primary_currency.as_str()),
            trade_client,
            runtime,
            overlay,
        );
    }
}

fn read_item_from_clipboard() -> Result<String, PlatformError> {
    let text = WaylandClipboard::new()?
        .read_text()?
        .ok_or(PlatformError::NoItemCopied)?;
    if looks_like_poe2_item(&text) {
        Ok(text)
    } else {
        Err(PlatformError::NoItemCopied)
    }
}

fn show_phase_for_seq(overlay: &OverlayHandle<OverlayState>, seq: u64, phase: PriceCheckPhase) {
    show_phase_for_seq_with_height(overlay, seq, phase, None);
}

fn show_phase_for_seq_with_height(
    overlay: &OverlayHandle<OverlayState>,
    seq: u64,
    phase: PriceCheckPhase,
    popup_height: Option<f32>,
) {
    overlay.update(move |state, _| {
        if state.request_seq == seq {
            if let Some(height) = popup_height {
                state.popup_height = height;
            }
            let is_active = matches!(phase, PriceCheckPhase::Active(_));
            let request_keys = is_active && !state.hold_active;
            state.phase = phase;
            if is_active {
                state.enable_outside(OVERLAY_WIDTH, state.popup_height);
            } else if let Some(handle) = &state.overlay {
                handle.set_outside(None);
            }
            if request_keys && let Some(handle) = &state.overlay {
                handle.request_keys();
                state.keys_active = true;
            }
        }
    });
    overlay.show();
}

#[allow(
    clippy::too_many_arguments,
    reason = "copy failure updates overlay phase, toast size, and auto-dismiss deadline"
)]
fn show_copy_failure(
    overlay: &OverlayHandle<OverlayState>,
    seq: u64,
    err: &PlatformError,
    target_label: &str,
    copy_ms: u128,
    from_clipboard: bool,
    auto_dismiss: &mut Option<(Instant, u64)>,
) {
    let phase = match err {
        PlatformError::NoItemCopied | PlatformError::Timeout => {
            let rect = placement_rect_with_size(TOAST_WIDTH, TOAST_HEIGHT);
            overlay.set_placement(Some(to_placement(rect)));
            let (detail, ttl_ms) = if from_clipboard {
                ("No PoE 2 item in clipboard", 1800)
            } else {
                ("No item under cursor", 1000)
            };
            *auto_dismiss = Some((Instant::now() + Duration::from_millis(ttl_ms), seq));
            PriceCheckPhase::NoItem {
                detail: detail.into(),
            }
        }
        other => {
            let message = format!("{other} (target={target_label})");
            eprintln!("price-check copy err: latency_ms={copy_ms} err={message}");
            PriceCheckPhase::Error { message }
        }
    };
    show_phase_for_seq(overlay, seq, phase);
}

#[allow(
    clippy::too_many_arguments,
    reason = "search runner borrows request, client, runtime, overlay, and currency preference directly"
)]
fn execute_search_update(
    seq: u64,
    league: &str,
    request: &TradeSearchRequest,
    max_fetch_listings: usize,
    preferred_currency: Option<&str>,
    trade_client: Option<&TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
) {
    let fallback_url = trade2_browser_url_with_query(league, None, Some(request));
    let Some(client) = trade_client else {
        let outcome = SearchOutcome::Failed {
            message: "HTTP trade client is unavailable (check credentials / User-Agent)".into(),
            browser_url: fallback_url,
        };
        apply_search_outcome(overlay, seq, 0, outcome);
        return;
    };

    let started = Instant::now();
    let res = runtime.block_on(client.search_and_fetch_with_currency(
        league,
        request,
        max_fetch_listings,
        preferred_currency,
    ));
    let elapsed_ms = started.elapsed().as_millis();

    let outcome = match res {
        Ok(result) => SearchOutcome::Results(result),
        Err(TradeError::CloudflareChallenge { search_url }) => SearchOutcome::CloudflareChallenge {
            search_url: search_url.unwrap_or(fallback_url),
        },
        Err(TradeError::RateLimited {
            retry_after_secs, ..
        }) => SearchOutcome::RateLimited {
            retry_after_secs,
            browser_url: fallback_url,
        },
        Err(TradeError::SessionExpired) => SearchOutcome::SessionExpired {
            browser_url: fallback_url,
        },
        Err(err) => SearchOutcome::Failed {
            message: err.to_string(),
            browser_url: fallback_url,
        },
    };

    apply_search_outcome(overlay, seq, elapsed_ms, outcome);
}

fn apply_search_outcome(
    overlay: &OverlayHandle<OverlayState>,
    seq: u64,
    elapsed_ms: u128,
    outcome: SearchOutcome,
) {
    overlay.update(move |state, _| {
        if state.request_seq == seq
            && let PriceCheckPhase::Active(active) = &mut state.phase
        {
            active.search_ms = Some(elapsed_ms);
            active.outcome = outcome;
        }
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "save handler updates settings, credentials, client, tray, and log watcher directly"
)]
fn handle_save_settings(
    new_settings: AppSettings,
    new_credentials: TradeCredentials,
    settings: &mut AppSettings,
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    tray: Option<&Tray>,
    log_path_tx: &Sender<Option<PathBuf>>,
    hotkey_cfg_tx: Option<&Sender<HotkeyConfig>>,
    hyprland_hotkeys: Option<&mut HyprlandHotkeyManager>,
    app: &AppHandle<AppState>,
) {
    if let Err(err) = SettingsStore::save_default(&new_settings) {
        let msg = format!("Failed to save settings: {err}");
        app.update(move |state, _| {
            state.saving = false;
            state.status_message = Some((msg, true));
        });
        return;
    }

    if let Err(err) = CredentialsStore::save_default(&new_credentials) {
        let msg = format!("Failed to save credentials: {err}");
        app.update(move |state, _| {
            state.saving = false;
            state.status_message = Some((msg, true));
        });
        return;
    }

    let next_client = match TradeClient::new(new_credentials.clone()) {
        Ok(client) => client,
        Err(err) => {
            let msg = format!("Saved, but trade client failed: {err}");
            app.update(move |state, _| {
                state.saving = false;
                state.status_message = Some((msg, true));
            });
            return;
        }
    };

    *settings = new_settings;
    *credentials = new_credentials;
    *trade_client = Some(next_client);
    let _ = log_path_tx.send(settings.client_txt_path.as_ref().map(PathBuf::from));
    let (_, reload_err) = reload_hotkeys(settings, hotkey_cfg_tx, hyprland_hotkeys);
    if let Some(err) = reload_err {
        eprintln!("bargain_poe2 shortcut reload warning: {err}");
    }
    if let Some(tray_handle) = tray {
        tray_handle.set_menu(build_tray_menu(&settings.league));
        tray_handle.set_tooltip(format!("bargain_poe2 ({})", settings.league));
    }

    let league = settings.league.clone();
    app.update(move |state, _| {
        state.saving = false;
        state.status_message = Some((format!("Saved settings for league \"{league}\"."), false));
    });
}

fn handle_fetch_leagues(
    trade_client: Option<&TradeClient>,
    runtime: &tokio::runtime::Runtime,
    app: &AppHandle<AppState>,
    open_picker: bool,
) {
    let Some(client) = trade_client else {
        app.update(|state, _| {
            state.leagues_loading = false;
            state.status_message = Some(("Trade client unavailable.".into(), true));
        });
        return;
    };

    match runtime.block_on(client.fetch_leagues()) {
        Ok(leagues) => {
            let names: Vec<String> = leagues.into_iter().map(|l| l.id).collect();
            let count = names.len();
            app.update(move |state, _| {
                state.leagues_loading = false;
                state.available_leagues = names;
                state.status_message = Some((format!("Loaded {count} leagues."), false));
                if open_picker && !state.available_leagues.is_empty() {
                    state.open_league_picker();
                }
            });
        }
        Err(err) => {
            let msg = format!("Failed to load leagues: {err}");
            app.update(move |state, _| {
                state.leagues_loading = false;
                state.status_message = Some((msg, true));
            });
        }
    }
}

fn to_placement(rect: OverlayRect) -> OverlayPlacement {
    OverlayPlacement::Rect {
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
    }
}
