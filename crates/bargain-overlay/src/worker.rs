//! Background worker loops for IPC triggers, uinput copy, parsing, `trade2` API, and settings.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use bargain_parser::{
    ClientLogEvent, PreselectOverrides, parse_client_log_line, parse_item_default,
};
use bargain_platform::{
    AppSettings, ChatCommand, ClientLogTailer, ClipboardBackend, HotkeyEvent, ModifierKey,
    OverlayRect, PlatformError, RegexHotkey, SettingsStore, TriggerCommand, TriggerServer,
    WaylandClipboard, looks_like_poe2_item,
};
#[cfg(target_os = "linux")]
use bargain_platform::{EvdevHotkeyListener, HotkeyConfig};
use bargain_trade::{
    CredentialsStore, DEFAULT_ECONOMY_TTL_SECS, EconomySnapshot, TradeClient, TradeCredentials,
    TradeError, TradeSearchRequest, trade2_browser_url_with_query,
};
use rune::{AppHandle, OverlayHandle, OverlayPlacement, Tray};

use crate::economy_worker::{
    EconomyManager, handle_travel_to_hideout, perform_copy, placement_rect_for_item,
    placement_rect_with_size, resolve_context,
};
use crate::macro_worker::handle_update_hotkeys;
use crate::platform_bridge::{PlatformHotkeys, PlatformInjector};
use crate::popup_view::{TOAST_HEIGHT, TOAST_WIDTH};
use crate::state::{
    ActiveCheck, AppState, OverlayState, PreferencePatch, PriceCheckPhase, SearchOutcome,
    WhisperNotice, apply_preference_patch, sample_demo_active,
};
use crate::tray::build_tray_menu;

pub const OVERLAY_WIDTH: f32 = 640.0;
pub const OVERLAY_HEIGHT: f32 = 684.0;

#[cfg(target_os = "linux")]
const HOTKEY_POLL_INTERVAL: Duration = Duration::from_millis(12);
const LOG_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_RECENT_WHISPERS: usize = 5;

/// Origin of a price-check trigger for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerSource {
    HyprlandBind,
    #[allow(dead_code, reason = "constructed on Linux by evdev watcher")]
    Evdev,
    #[allow(dead_code, reason = "constructed on Windows by WH_KEYBOARD_LL hook")]
    WindowsHook,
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
    OpenItemSearch,
    OpenSettings,
    UpdateHotkeys {
        hotkey_hold: Option<String>,
        hotkey_locked: Option<String>,
        hotkey_settings: Option<String>,
        hotkey_item_search: Option<String>,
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
    FetchIcons(Vec<String>),
    EconomyRefreshed {
        league: String,
        result: Result<Box<EconomySnapshot>, String>,
    },
    ImportCurlFromClipboard {
        retry_overlay_search: bool,
    },
    ReloadCredentials,
    InstallChromeHost,
    OpenFolder(PathBuf),
    ChatCommand {
        id: String,
        held_modifiers: Vec<ModifierKey>,
    },
    RegexHotkey {
        id: String,
        held_modifiers: Vec<ModifierKey>,
    },
    UpdateMacros {
        chat_commands: Vec<ChatCommand>,
        regex_hotkeys: Vec<RegexHotkey>,
    },
    CopyText(String),
    ClientLog(ClientLogEvent),
    CheckUpdates,
    ApplyUpdate {
        tag: String,
        asset_url: String,
        sha256_url: String,
    },
    RestartAfterUpdate,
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
    pub hotkeys: PlatformHotkeys,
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
        let cmd = match server.accept_command() {
            Ok(TriggerCommand::PriceCheck) => WorkerCommand::PriceCheck {
                source: TriggerSource::UnixSocket,
                mode: TriggerMode::Locked,
                held_modifiers: Vec::new(),
            },
            Ok(TriggerCommand::PriceCheckHold) => WorkerCommand::PriceCheck {
                source: TriggerSource::HyprlandBind,
                mode: TriggerMode::Hold,
                held_modifiers: Vec::new(),
            },
            Ok(TriggerCommand::PriceCheckHoldRelease) => {
                // Hide immediately on the UI thread even if an HTTP search is in flight.
                overlay.update(|state, _| {
                    let _ = state.release_hold();
                });
                WorkerCommand::PriceCheckHoldRelease
            }
            Ok(TriggerCommand::PriceCheckLocked) => WorkerCommand::PriceCheck {
                source: TriggerSource::HyprlandBind,
                mode: TriggerMode::Locked,
                held_modifiers: Vec::new(),
            },
            Ok(TriggerCommand::ChatCommand(id)) => WorkerCommand::ChatCommand {
                id,
                held_modifiers: Vec::new(),
            },
            Ok(TriggerCommand::RegexHotkey(id)) => WorkerCommand::RegexHotkey {
                id,
                held_modifiers: Vec::new(),
            },
            Ok(TriggerCommand::ToggleOverlay) => WorkerCommand::ToggleOverlay,
            Ok(TriggerCommand::ItemSearch) => WorkerCommand::OpenItemSearch,
            Ok(TriggerCommand::Settings) => WorkerCommand::OpenSettings,
            Ok(TriggerCommand::ReloadCredentials) => WorkerCommand::ReloadCredentials,
            Ok(TriggerCommand::Ping) => continue,
            Ok(TriggerCommand::Quit) => {
                let _ = worker_tx.send(WorkerCommand::Quit);
                app.quit();
                break;
            }
            Err(err) => {
                eprintln!("bargain_poe2 trigger server: {err}");
                continue;
            }
        };
        if worker_tx.send(cmd).is_err() {
            break;
        }
    }
}

/// Worker body: passively watches keyboard `evdev` nodes for configured global hotkeys.
#[cfg(target_os = "linux")]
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
            if !forward_hotkey_event(event, TriggerSource::Evdev, worker_tx) {
                return;
            }
        }

        match cfg_rx.recv_timeout(HOTKEY_POLL_INTERVAL) {
            Ok(next_config) => {
                if let Some(release_event) = listener.set_config(next_config)
                    && !forward_hotkey_event(release_event, TriggerSource::Evdev, worker_tx)
                {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

pub(crate) fn forward_hotkey_event(
    event: HotkeyEvent,
    source: TriggerSource,
    worker_tx: &Sender<WorkerCommand>,
) -> bool {
    let cmd = match event {
        HotkeyEvent::PriceCheckHoldPressed { held_modifiers } => WorkerCommand::PriceCheck {
            source,
            mode: TriggerMode::Hold,
            held_modifiers,
        },
        HotkeyEvent::PriceCheckHoldReleased => WorkerCommand::PriceCheckHoldRelease,
        HotkeyEvent::PriceCheckLocked { held_modifiers } => WorkerCommand::PriceCheck {
            source,
            mode: TriggerMode::Locked,
            held_modifiers,
        },
        HotkeyEvent::OpenSettings => WorkerCommand::OpenSettings,
        HotkeyEvent::ItemSearch => WorkerCommand::OpenItemSearch,
        HotkeyEvent::ChatCommand(id) => WorkerCommand::ChatCommand {
            id,
            held_modifiers: Vec::new(),
        },
        HotkeyEvent::RegexHotkey(id) => WorkerCommand::RegexHotkey {
            id,
            held_modifiers: Vec::new(),
        },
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

    let mut injector = match PlatformInjector::new() {
        Ok(dev) => Some(dev),
        Err(err) => {
            eprintln!("bargain_poe2 input injector pre-init failed: {err}");
            None
        }
    };

    let WorkerContext {
        overlay,
        app,
        worker_tx,
        tray,
        log_path_tx,
        mut hotkeys,
        initial_settings,
        initial_credentials,
        allow_unfocused,
    } = ctx;

    let mut settings = initial_settings;
    let mut credentials = initial_credentials.clone();
    let mut trade_client = build_trade_client(initial_credentials);
    let mut economy = EconomyManager::new();
    economy.load_on_startup(&settings.league, &worker_tx, &app, &overlay);
    crate::updater_worker::init_updater_on_startup(settings.auto_check_updates, &app);
    let mut visible = false;
    let mut next_seq: u64 = 1;
    let mut poe2_log_focused: Option<bool> = None;
    let mut last_whisper_sender: Option<String> = None;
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
                            &overlay,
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
            &mut hotkeys,
            allow_unfocused,
            &mut visible,
            &mut next_seq,
            &mut poe2_log_focused,
            &mut last_whisper_sender,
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
    injector: &mut Option<PlatformInjector>,
    runtime: &tokio::runtime::Runtime,
    overlay: &OverlayHandle<OverlayState>,
    app: &AppHandle<AppState>,
    worker_tx: &Sender<WorkerCommand>,
    tray: Option<&Tray>,
    log_path_tx: &Sender<Option<PathBuf>>,
    hotkeys: &mut PlatformHotkeys,
    allow_unfocused: bool,
    visible: &mut bool,
    next_seq: &mut u64,
    poe2_log_focused: &mut Option<bool>,
    last_whisper_sender: &mut Option<String>,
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
        WorkerCommand::FetchIcons(urls) => {
            overlay.update(move |state, _| {
                crate::icon_cache::request_icons(state, urls);
            });
        }
        WorkerCommand::RefreshEconomy { force } => {
            if force {
                *next_economy_sync = Instant::now() + Duration::from_secs(DEFAULT_ECONOMY_TTL_SECS);
            }
            economy.load_cached_and_maybe_refresh(&settings.league, force, worker_tx, app, overlay);
        }
        WorkerCommand::EconomyRefreshed { league, result } => {
            economy.apply_refresh_result(
                &settings.league,
                &league,
                result.map(|b| *b),
                app,
                overlay,
            );
        }
        WorkerCommand::ShowDemo => {
            *auto_dismiss = None;
            *visible = true;
            let demo = sample_demo_active(&settings.league, &settings.listing_status);
            let rect = placement_rect_for_item(Some(demo.mods.len()), false, false, true);
            overlay.set_placement(Some(to_placement(rect)));
            let seq = *next_seq;
            overlay.update(move |state, _| {
                state.request_seq = seq;
                state.hold_active = false;
                state.hold_pinned = false;
                state.set_popup_rect(rect);
                state.phase = PriceCheckPhase::Active(Box::new(demo));
                state.enable_outside(rect.width, rect.height);
            });
            overlay.show();
        }
        WorkerCommand::ToggleOverlay => {
            *auto_dismiss = None;
            handle_toggle_overlay(visible, settings, overlay);
        }
        WorkerCommand::OpenItemSearch => {
            *pending_search = None;
            *visible = true;
            crate::item_search::handle_open_item_search(
                settings,
                economy.snapshot_arc(),
                overlay,
                next_seq,
                auto_dismiss,
            );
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
            hotkey_item_search,
            hotkey_backend,
        } => {
            handle_update_hotkeys(
                hotkey_hold,
                hotkey_locked,
                hotkey_settings,
                hotkey_item_search,
                hotkey_backend,
                settings,
                hotkeys,
                app,
            );
        }
        WorkerCommand::UpdatePreferences(patch) => {
            let prev_league = settings.league.clone();
            handle_update_preferences(*patch, settings, tray, app);
            let (theme, dark, show_wiki, show_db, show_coe) = (
                settings.theme.clone(),
                settings.dark_mode,
                settings.show_wiki_link,
                settings.show_poe2db_link,
                settings.show_coe_link,
            );
            overlay.update(move |s, _| {
                s.theme = theme;
                s.dark = dark;
                s.show_wiki_link = show_wiki;
                s.show_poe2db_link = show_db;
                s.show_coe_link = show_coe;
            });
            if !settings.league.eq_ignore_ascii_case(&prev_league) {
                economy.load_cached_and_maybe_refresh(
                    &settings.league,
                    false,
                    worker_tx,
                    app,
                    overlay,
                );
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
            let mon_h = crate::economy_worker::current_monitor_logical_height();
            overlay.update(move |state, _| {
                if let PriceCheckPhase::Active(active) = &state.phase {
                    let target_h = crate::popup_view::popup_height_for_mods(
                        active.mods.len(),
                        active.economy.is_some(),
                        mon_h,
                    );
                    let next_rect =
                        bargain_platform::expand_rect_upward(state.popup_rect, target_h, mon_h);
                    if (next_rect.height - state.popup_rect.height).abs() > 0.5
                        || (next_rect.y - state.popup_rect.y).abs() > 0.5
                    {
                        state.set_popup_rect(next_rect);
                        if let Some(handle) = &state.overlay {
                            handle.set_placement(Some(to_placement(next_rect)));
                            state.enable_outside(next_rect.width, next_rect.height);
                        }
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
                hotkeys,
                app,
            );
            let (has_sess, theme, dark, show_wiki, show_db, show_coe) = (
                credentials
                    .poesessid
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty()),
                settings.theme.clone(),
                settings.dark_mode,
                settings.show_wiki_link,
                settings.show_poe2db_link,
                settings.show_coe_link,
            );
            overlay.update(move |s, _| {
                s.has_poesessid = has_sess;
                s.theme = theme;
                s.dark = dark;
                s.show_wiki_link = show_wiki;
                s.show_poe2db_link = show_db;
                s.show_coe_link = show_coe;
            });
            if !settings.league.eq_ignore_ascii_case(&prev_league) {
                economy.load_cached_and_maybe_refresh(
                    &settings.league,
                    false,
                    worker_tx,
                    app,
                    overlay,
                );
            }
        }
        WorkerCommand::FetchLeagues { open_picker } => {
            handle_fetch_leagues(trade_client.as_ref(), runtime, app, open_picker);
        }
        WorkerCommand::ImportCurlFromClipboard {
            retry_overlay_search,
        } => {
            crate::native_host::handle_import_curl(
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
        WorkerCommand::CheckUpdates => {
            crate::updater_worker::spawn_update_check(app.clone());
        }
        WorkerCommand::ApplyUpdate {
            tag,
            asset_url,
            sha256_url,
        } => {
            crate::updater_worker::spawn_update_apply(tag, asset_url, sha256_url, app.clone());
        }
        WorkerCommand::RestartAfterUpdate => {
            crate::updater_worker::restart_after_update(worker_tx, app);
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
            crate::native_host::handle_reload_credentials(
                credentials,
                trade_client,
                runtime,
                overlay,
                app,
            );
        }
        WorkerCommand::InstallChromeHost => {
            crate::native_host::handle_install_chrome_host(app);
        }
        WorkerCommand::OpenFolder(path) => {
            crate::native_host::handle_open_folder(&path, app);
        }
        WorkerCommand::ChatCommand { id, held_modifiers } => {
            crate::macro_worker::handle_chat_command(
                &id,
                &held_modifiers,
                settings,
                last_whisper_sender.as_deref(),
                injector,
                allow_unfocused,
                *poe2_log_focused,
            );
        }
        WorkerCommand::RegexHotkey { id, held_modifiers } => {
            crate::macro_worker::handle_regex_hotkey(
                &id,
                &held_modifiers,
                settings,
                injector,
                overlay,
                next_seq,
                auto_dismiss,
                allow_unfocused,
                *poe2_log_focused,
            );
        }
        WorkerCommand::UpdateMacros {
            chat_commands,
            regex_hotkeys,
        } => crate::macro_worker::handle_update_macros(
            chat_commands,
            regex_hotkeys,
            settings,
            hotkeys,
            app,
        ),
        WorkerCommand::ClientLog(event) => {
            handle_client_log(
                event,
                settings,
                tray,
                overlay,
                app,
                poe2_log_focused,
                last_whisper_sender,
            );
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
        let rect = placement_rect_for_item(Some(demo.mods.len()), false, false, true);
        overlay.set_placement(Some(to_placement(rect)));
        overlay.update(move |state, _| {
            if matches!(state.phase, PriceCheckPhase::Hidden) {
                state.set_popup_rect(rect);
                state.phase = PriceCheckPhase::Active(Box::new(demo));
                state.enable_outside(rect.width, rect.height);
            }
        });
        overlay.show();
    } else {
        overlay.update(|state, _| state.dismiss());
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
    last_whisper_sender: &mut Option<String>,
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
            *last_whisper_sender = Some(from.clone());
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
    injector: &mut Option<PlatformInjector>,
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
        if matches!(
            source,
            TriggerSource::Evdev | TriggerSource::HyprlandBind | TriggerSource::WindowsHook
        ) {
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
    let overrides =
        PreselectOverrides::from_csv(&settings.always_select_mods, &settings.always_ignore_mods);
    let active = ActiveCheck::new_with_options(
        item,
        raw_text,
        settings.league.clone(),
        copy_ms,
        settings.effective_min_tolerance(),
        &settings.listing_status,
        settings.primary_currency.clone(),
        bargain_parser::PreselectMode::from_str_lossy(&settings.preselect_mode),
        &overrides,
        economy_entry,
        economy.snapshot(),
    );
    let with_outcome = !pure_economy && settings.auto_search_mode != "manual";
    let sized_rect = placement_rect_for_item(
        Some(active.mods.len()),
        has_economy,
        pure_economy,
        with_outcome,
    );
    overlay.set_placement(Some(to_placement(sized_rect)));
    dispatch_active_check(
        seq,
        active,
        sized_rect,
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
    popup_rect: OverlayRect,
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
        show_phase_for_seq_with_rect(
            overlay,
            seq,
            PriceCheckPhase::Active(Box::new(active)),
            Some(popup_rect),
        );
        return;
    }

    if settings.auto_search_mode == "delay" {
        let delay_ms = settings.auto_search_delay_ms;
        active.outcome = SearchOutcome::Waiting {
            delay_ms,
            browser_url,
        };
        show_phase_for_seq_with_rect(
            overlay,
            seq,
            PriceCheckPhase::Active(Box::new(active)),
            Some(popup_rect),
        );
        *pending_search = Some((Instant::now() + Duration::from_millis(delay_ms), seq));
    } else {
        show_phase_for_seq_with_rect(
            overlay,
            seq,
            PriceCheckPhase::Active(Box::new(active)),
            Some(popup_rect),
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
    show_phase_for_seq_with_rect(overlay, seq, phase, None);
}

fn show_phase_for_seq_with_rect(
    overlay: &OverlayHandle<OverlayState>,
    seq: u64,
    phase: PriceCheckPhase,
    popup_rect: Option<OverlayRect>,
) {
    overlay.update(move |state, _| {
        if state.request_seq == seq {
            if let Some(rect) = popup_rect {
                state.set_popup_rect(rect);
            }
            let is_active = matches!(phase, PriceCheckPhase::Active(_));
            let request_keys = is_active && !state.hold_active;
            state.phase = phase;
            if is_active {
                state.enable_outside(OVERLAY_WIDTH, state.popup_height);
                if let PriceCheckPhase::Active(active) = &state.phase {
                    let urls = crate::icon_cache::active_check_icon_urls(
                        active,
                        state.economy_snapshot.as_deref(),
                    );
                    crate::icon_cache::request_icons(state, urls);
                }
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
            let urls = crate::icon_cache::active_check_icon_urls(
                active,
                state.economy_snapshot.as_deref(),
            );
            crate::icon_cache::request_icons(state, urls);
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
    hotkeys: &mut PlatformHotkeys,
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
    let (_, reload_err) = hotkeys.reload(settings);
    if let Some(err) = reload_err {
        eprintln!("bargain_poe2 shortcut reload warning: {err}");
    }
    if let Some(tray_handle) = tray {
        tray_handle.set_menu(build_tray_menu(&settings.league));
        tray_handle.set_tooltip(format!("bargain_poe2 ({})", settings.league));
    }

    let league = settings.league.clone();
    let has_sess = credentials
        .poesessid
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    app.update(move |state, _| {
        state.saving = false;
        state.has_poesessid = has_sess;
        state.status_message = Some((format!("Saved settings for league \"{league}\"."), false));
    });
}

pub(crate) fn handle_fetch_leagues(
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
                if open_picker {
                    state.status_message = Some((msg, true));
                }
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
