//! Background worker loops for IPC triggers, uinput copy, parsing, `trade2` API, and settings.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use bargain_parser::{ClientLogEvent, parse_client_log_line, parse_item_default};
use bargain_platform::{
    AppSettings, AuthBrowserConfig, AuthBrowserOutcome, ClientLogTailer, ClipboardBackend,
    ClipboardTarget, CompositorKind, CopyTiming, HyprlandClient, OverlayRect, PlatformError,
    SettingsStore, TriggerCommand, TriggerServer, UinputInjector, WaylandClipboard, X11Clipboard,
    copy_item_with_sentinel, detect_compositor, detect_gamescope, is_poe2_window,
    placement_for_cursor, run_auth_browser_session,
};
use bargain_trade::{
    CredentialsStore, TradeClient, TradeCredentials, TradeError, TradeSearchRequest,
    trade2_browser_url_with_query,
};
use rune::{AppHandle, OverlayHandle, OverlayPlacement, Tray};

use crate::state::{
    ActiveCheck, AppState, OverlayState, PriceCheckPhase, SearchOutcome, WhisperNotice,
    sample_demo_active,
};
use crate::tray::build_tray_menu;

pub const OVERLAY_WIDTH: f32 = 520.0;
pub const OVERLAY_HEIGHT: f32 = 684.0;

const COPY_TIMEOUT: Duration = Duration::from_millis(450);
const COPY_POLL_INTERVAL: Duration = Duration::from_millis(12);
const LOG_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_RECENT_WHISPERS: usize = 5;

/// Origin of a price-check trigger for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSource {
    UnixSocket,
    Portal,
    Tray,
}

/// Messages processed by the background price-check and trade worker thread.
pub enum WorkerCommand {
    PriceCheck(TriggerSource),
    SearchItem {
        seq: u64,
        league: String,
        request: Box<TradeSearchRequest>,
    },
    SaveSettings {
        settings: AppSettings,
        credentials: TradeCredentials,
    },
    FetchLeagues,
    RunAuthBrowser {
        retry_overlay_search: bool,
    },
    AuthBrowserFinished {
        result: Result<AuthBrowserOutcome, String>,
        retry_overlay_search: bool,
    },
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
    pub tray: Option<Tray>,
    pub worker_tx: Sender<WorkerCommand>,
    pub log_path_tx: Sender<Option<PathBuf>>,
    pub initial_settings: AppSettings,
    pub initial_credentials: TradeCredentials,
    pub allow_unfocused: bool,
}

/// Worker body: accepts commands on the local Unix trigger socket and forwards them.
pub fn run_trigger_server(
    server: &TriggerServer,
    worker_tx: &Sender<WorkerCommand>,
    app: &AppHandle<AppState>,
) {
    loop {
        match server.accept_command() {
            Ok(TriggerCommand::PriceCheck) => {
                if worker_tx
                    .send(WorkerCommand::PriceCheck(TriggerSource::UnixSocket))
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

/// Worker body: incrementally tails PoE 2's `Client.txt` and forwards parsed events.
pub fn run_client_log_watcher(
    initial_path: Option<PathBuf>,
    path_rx: &Receiver<Option<PathBuf>>,
    worker_tx: &Sender<WorkerCommand>,
) {
    let mut watched_path = initial_path;
    let mut tailer: Option<ClientLogTailer> = None;

    loop {
        if tailer.is_none()
            && let Some(path) = &watched_path
        {
            match ClientLogTailer::open_at_end(path) {
                Ok(opened) => tailer = Some(opened),
                Err(err) => {
                    eprintln!("bargain_poe2 Client.txt watch warning: {err}");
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
pub fn run_price_check_worker(rx: Receiver<WorkerCommand>, ctx: WorkerContext) {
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
        tray,
        worker_tx,
        log_path_tx,
        initial_settings,
        initial_credentials,
        allow_unfocused,
    } = ctx;

    let mut settings = initial_settings;
    let mut credentials = initial_credentials.clone();
    let mut trade_client = build_trade_client(initial_credentials);
    let mut visible = false;
    let mut next_seq: u64 = 1;
    let mut poe2_log_focused: Option<bool> = None;

    for cmd in rx {
        if matches!(cmd, WorkerCommand::Quit) {
            app.quit();
            break;
        }
        dispatch_command(
            cmd,
            &mut settings,
            &mut credentials,
            &mut trade_client,
            &mut injector,
            &runtime,
            &overlay,
            &app,
            tray.as_ref(),
            &worker_tx,
            &log_path_tx,
            allow_unfocused,
            &mut visible,
            &mut next_seq,
            &mut poe2_log_focused,
        );
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "worker dispatcher borrows loop-local runtime state directly without wrapper allocation"
)]
fn dispatch_command(
    cmd: WorkerCommand,
    settings: &mut AppSettings,
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    injector: &mut Option<UinputInjector>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
    tray: Option<&Tray>,
    worker_tx: &Sender<WorkerCommand>,
    log_path_tx: &Sender<Option<PathBuf>>,
    allow_unfocused: bool,
    visible: &mut bool,
    next_seq: &mut u64,
    poe2_log_focused: &mut Option<bool>,
) {
    match cmd {
        WorkerCommand::Quit => {}
        WorkerCommand::ShowDemo => {
            *visible = true;
            let rect = current_placement_rect();
            overlay.set_placement(Some(to_placement(rect)));
            let demo = sample_demo_active(&settings.league, &settings.listing_status);
            let seq = *next_seq;
            overlay.update(move |state, _| {
                state.request_seq = seq;
                state.phase = PriceCheckPhase::Active(Box::new(demo));
            });
            overlay.show();
        }
        WorkerCommand::ToggleOverlay => handle_toggle_overlay(visible, settings, overlay),
        WorkerCommand::PriceCheck(source) => {
            *visible = true;
            *next_seq = next_seq.wrapping_add(1);
            handle_price_check(
                source,
                *next_seq,
                injector,
                settings,
                trade_client.as_ref(),
                runtime,
                overlay,
                allow_unfocused,
                *poe2_log_focused,
            );
        }
        WorkerCommand::SearchItem {
            seq,
            league,
            request,
        } => {
            *next_seq = (*next_seq).max(seq);
            execute_search_update(
                seq,
                &league,
                &request,
                settings.max_fetch_listings,
                trade_client.as_ref(),
                runtime,
                overlay,
            );
        }
        WorkerCommand::SaveSettings {
            settings: new_settings,
            credentials: new_credentials,
        } => {
            handle_save_settings(
                new_settings,
                new_credentials,
                settings,
                credentials,
                trade_client,
                tray,
                log_path_tx,
                app,
            );
        }
        WorkerCommand::FetchLeagues => {
            handle_fetch_leagues(trade_client.as_ref(), runtime, app);
        }
        WorkerCommand::RunAuthBrowser {
            retry_overlay_search,
        } => {
            spawn_auth_browser_worker(settings, credentials, worker_tx, retry_overlay_search);
        }
        WorkerCommand::AuthBrowserFinished {
            result,
            retry_overlay_search,
        } => {
            handle_auth_finished(
                result,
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
        let rect = current_placement_rect();
        overlay.set_placement(Some(to_placement(rect)));
        let league = settings.league.clone();
        let status = settings.listing_status.clone();
        overlay.update(move |state, _| {
            if matches!(state.phase, PriceCheckPhase::Hidden) {
                state.phase =
                    PriceCheckPhase::Active(Box::new(sample_demo_active(&league, &status)));
            }
        });
        overlay.show();
    } else {
        overlay.update(|state, _| state.dismiss());
    }
}

fn spawn_auth_browser_worker(
    settings: &AppSettings,
    credentials: &TradeCredentials,
    worker_tx: &Sender<WorkerCommand>,
    retry_overlay_search: bool,
) {
    let config = AuthBrowserConfig {
        league: settings.league.clone(),
        timeout: Duration::from_secs(300),
        require_poesessid: false,
        previous_cf_clearance: credentials.cf_clearance.clone(),
    };
    let reply_tx = worker_tx.clone();
    std::thread::spawn(move || {
        let result = run_auth_browser_session(&config).map_err(|err| err.to_string());
        let _ = reply_tx.send(WorkerCommand::AuthBrowserFinished {
            result,
            retry_overlay_search,
        });
    });
}

#[allow(
    clippy::too_many_arguments,
    reason = "auth completion handler updates credentials, client, overlay, and settings directly"
)]
fn handle_auth_finished(
    result: Result<AuthBrowserOutcome, String>,
    retry_overlay_search: bool,
    settings: &AppSettings,
    credentials: &mut TradeCredentials,
    trade_client: &mut Option<TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
) {
    overlay.update(|state, _| state.auth_in_progress = false);

    let outcome = match result {
        Ok(outcome) => outcome,
        Err(msg) => {
            app.update(move |state, _| {
                state.auth_in_progress = false;
                state.status_message = Some((msg, true));
            });
            return;
        }
    };

    let merged = TradeCredentials {
        poesessid: outcome.poesessid.or_else(|| credentials.poesessid.clone()),
        cf_clearance: outcome
            .cf_clearance
            .or_else(|| credentials.cf_clearance.clone()),
        user_agent: outcome.user_agent,
    };

    if let Err(err) = CredentialsStore::save_default(&merged) {
        let msg = format!("Failed to save captured cookies: {err}");
        app.update(move |state, _| {
            state.auth_in_progress = false;
            state.status_message = Some((msg, true));
        });
        return;
    }

    let next_client = match TradeClient::new(merged.clone()) {
        Ok(client) => client,
        Err(err) => {
            let msg = format!("Cookies saved, but trade client failed: {err}");
            app.update(move |state, _| {
                state.auth_in_progress = false;
                state.status_message = Some((msg, true));
            });
            return;
        }
    };

    *credentials = merged.clone();
    *trade_client = Some(next_client);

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
        "Browser session saved for \"{}\" (POESESSID={sess_state}, cf_clearance={cf_state}).",
        settings.league
    );

    app.update(move |state, _| {
        state.auth_in_progress = false;
        state
            .poesessid
            .replace_str(merged.poesessid.as_deref().unwrap_or_default());
        state
            .cf_clearance
            .replace_str(merged.cf_clearance.as_deref().unwrap_or_default());
        state.user_agent = rune::TextEdit::new(merged.user_agent);
        state.status_message = Some((status_text, false));
    });

    handle_fetch_leagues(trade_client.as_ref(), runtime, app);
    if retry_overlay_search {
        overlay.update(|state, _| state.trigger_research());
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
    reason = "worker handler borrows runtime, client, overlay, and settings directly without wrapper allocation"
)]
fn handle_price_check(
    source: TriggerSource,
    seq: u64,
    injector: &mut Option<UinputInjector>,
    settings: &AppSettings,
    trade_client: Option<&TradeClient>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    allow_unfocused: bool,
    poe2_log_focused: Option<bool>,
) {
    let started = Instant::now();
    overlay.update(move |state, _| {
        state.request_seq = seq;
        state.phase = PriceCheckPhase::Copying { source };
    });

    let (target_label, clipboard_target, rect, poe2_focused, active_class) =
        resolve_context(poe2_log_focused);
    overlay.set_placement(Some(to_placement(rect)));

    if !poe2_focused && !allow_unfocused {
        let latency_ms = started.elapsed().as_millis();
        eprintln!(
            "price-check skipped: GameNotFocused active_class={active_class} latency_ms={latency_ms} source={source:?}"
        );
        overlay.update(move |state, _| {
            if state.request_seq == seq {
                state.phase = PriceCheckPhase::GameNotFocused { active_class };
            }
        });
        overlay.show();
        return;
    }

    let copy_result = perform_copy(injector, &clipboard_target, settings.restore_clipboard);
    let copy_ms = started.elapsed().as_millis();

    let raw_text = match copy_result {
        Ok(text) => text,
        Err(PlatformError::NoItemCopied) => {
            overlay.update(move |state, _| {
                if state.request_seq == seq {
                    state.phase = PriceCheckPhase::NoItem {
                        detail: format!("Clipboard did not contain PoE 2 item ({target_label})"),
                    };
                }
            });
            overlay.show();
            return;
        }
        Err(PlatformError::Timeout) => {
            overlay.update(move |state, _| {
                if state.request_seq == seq {
                    state.phase = PriceCheckPhase::NoItem {
                        detail: format!(
                            "Copy timed out after {copy_ms} ms ({target_label}). Hover an item in PoE 2."
                        ),
                    };
                }
            });
            overlay.show();
            return;
        }
        Err(err) => {
            let message = format!("{err} (target={target_label})");
            eprintln!("price-check copy err: latency_ms={copy_ms} err={message}");
            overlay.update(move |state, _| {
                if state.request_seq == seq {
                    state.phase = PriceCheckPhase::Error { message };
                }
            });
            overlay.show();
            return;
        }
    };

    let item = match parse_item_default(&raw_text) {
        Ok(parsed) => parsed,
        Err(err) => {
            overlay.update(move |state, _| {
                if state.request_seq == seq {
                    state.phase = PriceCheckPhase::NoItem {
                        detail: format!("Parse error: {err}"),
                    };
                }
            });
            overlay.show();
            return;
        }
    };

    let active = ActiveCheck::new(
        item,
        settings.league.clone(),
        target_label,
        copy_ms,
        settings.min_roll_tolerance,
        &settings.listing_status,
    );
    let request = active.build_request();
    let league = settings.league.clone();

    overlay.update(move |state, _| {
        if state.request_seq == seq {
            state.phase = PriceCheckPhase::Active(Box::new(active));
        }
    });
    overlay.show();

    execute_search_update(
        seq,
        &league,
        &request,
        settings.max_fetch_listings,
        trade_client,
        runtime,
        overlay,
    );
}

fn execute_search_update(
    seq: u64,
    league: &str,
    request: &TradeSearchRequest,
    max_fetch_listings: usize,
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
    let res = runtime.block_on(client.search_and_fetch(league, request, max_fetch_listings));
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

fn current_placement_rect() -> OverlayRect {
    let default_rect = OverlayRect {
        x: 120.0,
        y: 80.0,
        width: OVERLAY_WIDTH,
        height: OVERLAY_HEIGHT,
    };
    let Ok(client) = HyprlandClient::from_env() else {
        return default_rect;
    };
    match (client.cursor_pos(), client.monitors()) {
        (Ok(cursor), Ok(monitors)) => {
            placement_for_cursor(cursor, &monitors, OVERLAY_WIDTH, OVERLAY_HEIGHT).1
        }
        _ => default_rect,
    }
}

fn resolve_context(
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

fn perform_copy(
    injector: &mut Option<UinputInjector>,
    target: &ClipboardTarget,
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
                || dev.send_copy(&[], CopyTiming::default(), false),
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
                || dev.send_copy(&[], CopyTiming::default(), false),
                COPY_TIMEOUT,
                COPY_POLL_INTERVAL,
                restore_clipboard,
            )
            .map(|out| out.text)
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
