//! Native `bargain_poe2` Path of Exile 2 price-check overlay daemon.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

mod cli;
mod demo_fixtures;
mod economy_worker;
mod filter_state;
mod icon_cache;
mod icons;
mod item_search;
mod macro_worker;
mod macros;
mod native_host;
mod onboarding_view;
mod platform_bridge;
mod popup_footer;
mod popup_header;
mod popup_view;
#[cfg(debug_assertions)]
mod preview;
mod query_builder;
mod settings_shell;
mod settings_tabs;
mod settings_view;
mod state;
mod theme;
mod theme_selector;
mod themes;
mod themes_data;
mod tray;
mod updater_worker;
mod worker;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use bargain_platform::{
    AppSettings, SettingsStore, TriggerCommand, TriggerServer, discover_poe2_client_txt,
    send_trigger,
};
use bargain_trade::{CredentialsStore, TradeCredentials};
use rune::{
    App, AppSpec, GlobalShortcutEvent, KeyEvent, KeyPolicy, OutsideHoleFrame, OverlayInput,
    OverlayOptions, OverlayPlacement, OverlaySpec, PointerButton, ShortcutPhase, Tx,
};
#[cfg(target_os = "linux")]
use rune::{ExclusiveZone, WaylandLayer};

use crate::cli::{
    CliMode, DaemonOptions, parse_args, print_help, run_import_curl, run_parse, run_probe,
    run_search, run_trigger,
};
#[cfg(target_os = "linux")]
use crate::platform_bridge::EvdevStart;
use crate::platform_bridge::setup_hotkey_backend;
use crate::popup_view::overlay_view;
use crate::settings_view::settings_view;
use crate::state::{AppState, OverlayState};
use crate::tray::spawn_tray;
#[cfg(target_os = "linux")]
use crate::worker::run_evdev_hotkey_watcher;
use crate::worker::{
    OVERLAY_HEIGHT, OVERLAY_WIDTH, TriggerMode, TriggerSource, WorkerCommand, WorkerContext,
    run_client_log_watcher, run_price_check_worker, run_trigger_server,
};

const APP_INSTANCE_ID: &str = "io.bargain_poe2.app";

fn on_settings_poll(state: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let flushed = state.flush_pending_toasts(tx);
    let ticked = state.toasts.tick(now, tx);
    flushed || ticked
}

fn on_overlay_poll(state: &mut OverlayState, now: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    if let crate::state::PriceCheckPhase::ItemSearch(search) = &mut state.phase {
        if let Some(until) = search.confirm_refresh_until
            && now >= until
        {
            search.confirm_refresh_until = None;
            changed = true;
        }
        if let Some(until) = search.confirm_league_until
            && now >= until
        {
            search.confirm_league_until = None;
            changed = true;
        }
    }
    changed
}

fn on_app_reopen(state: &mut AppState, _has_visible_windows: bool, _tx: &mut Tx) -> bool {
    if let Some(app) = &state.app {
        app.open();
        return true;
    }
    false
}

fn on_portal_hold_shortcut(state: &mut AppState, event: GlobalShortcutEvent, _: &mut Tx) {
    let Some(tx) = &state.worker_tx else {
        return;
    };
    let cmd = match event.phase {
        ShortcutPhase::Pressed => WorkerCommand::PriceCheck {
            source: TriggerSource::Portal,
            mode: TriggerMode::Hold,
            held_modifiers: Vec::new(),
        },
        ShortcutPhase::Released => WorkerCommand::PriceCheckHoldRelease,
    };
    let _ = tx.send(cmd);
}

fn on_portal_locked_shortcut(state: &mut AppState, _: &mut Tx) {
    if let Some(tx) = &state.worker_tx {
        let _ = tx.send(WorkerCommand::PriceCheck {
            source: TriggerSource::Portal,
            mode: TriggerMode::Locked,
            held_modifiers: Vec::new(),
        });
    }
}

fn on_portal_settings_shortcut(state: &mut AppState, _: &mut Tx) {
    if let Some(tx) = &state.worker_tx {
        let _ = tx.send(WorkerCommand::OpenSettings);
    }
}

fn on_portal_item_search_shortcut(state: &mut AppState, _: &mut Tx) {
    if let Some(tx) = &state.worker_tx {
        let _ = tx.send(WorkerCommand::OpenItemSearch);
    }
}

fn on_outside_press(state: &mut OverlayState, _: PointerButton, _: &mut Tx) {
    state.dismiss();
}

fn on_overlay_key(state: &mut OverlayState, event: &KeyEvent, _: &mut Tx) -> bool {
    if matches!(event.key, rune::Key::Escape) {
        state.dismiss();
        return true;
    }
    false
}

/// Worker body: loads persisted settings, credentials, and auto-discovered `Client.txt` before launch.
fn load_startup_config() -> (AppSettings, TradeCredentials, Option<String>, bool) {
    let (settings, is_first_run) = match SettingsStore::load_default() {
        Ok(Some(s)) => (s, false),
        Ok(None) => (AppSettings::default(), true),
        Err(err) => {
            eprintln!("bargain_poe2 settings load warning: {err}");
            (AppSettings::default(), false)
        }
    };
    let credentials = match CredentialsStore::load_default() {
        Ok(Some(c)) => c,
        Ok(None) => TradeCredentials::default(),
        Err(err) => {
            eprintln!("bargain_poe2 credentials load warning: {err}");
            TradeCredentials::default()
        }
    };
    let detected_client_txt = discover_poe2_client_txt()
        .into_iter()
        .find(|p| p.exists())
        .map(|p| p.display().to_string());
    (settings, credentials, detected_client_txt, is_first_run)
}

const OVERLAY_WINDOW_NAME: &str = "bargain_poe2-overlay";

fn build_overlay_spec() -> OverlaySpec<OverlayState> {
    let spec = OverlaySpec::new(
        OVERLAY_WINDOW_NAME,
        (OVERLAY_WIDTH, OVERLAY_HEIGHT),
        overlay_view,
    );
    #[cfg(target_os = "linux")]
    let spec = spec
        .wayland_layer(WaylandLayer::Overlay)
        .exclusive_zone(ExclusiveZone::Ignore);
    spec.options(OverlayOptions {
        placement: Some(OverlayPlacement::Rect {
            x: 120.0,
            y: 80.0,
            width: OVERLAY_WIDTH,
            height: OVERLAY_HEIGHT,
        }),
        input: OverlayInput::Regions,
        keys: KeyPolicy::OnDemand,
        ..Default::default()
    })
    .outside("bargain_poe2-outside", on_outside_press)
    .outside_hole_frame(OutsideHoleFrame::Overlay)
    .outside_all_outputs(true)
    .on_key(on_overlay_key)
    .poll(on_overlay_poll)
    .on_created(|created| {
        eprintln!("bargain_poe2 overlay created: {created:?}");
    })
}

#[allow(
    clippy::too_many_arguments,
    reason = "startup helper wires worker channels and optional evdev watcher in one place"
)]
fn spawn_background_services(
    worker_tx: &mpsc::Sender<WorkerCommand>,
    worker_rx: mpsc::Receiver<WorkerCommand>,
    log_path_rx: mpsc::Receiver<Option<PathBuf>>,
    initial_log_path: Option<PathBuf>,
    #[cfg(target_os = "linux")] evdev_start: Option<EvdevStart>,
    trigger_server: Option<TriggerServer>,
    worker_ctx: WorkerContext,
    overlay_handle: &rune::OverlayHandle<OverlayState>,
    app_handle: &rune::AppHandle<AppState>,
    auto_exit_secs: Option<u64>,
) {
    thread::spawn(move || {
        run_price_check_worker(&worker_rx, worker_ctx);
    });

    #[cfg(target_os = "linux")]
    if let Some((initial_cfg, cfg_rx)) = evdev_start {
        let evdev_tx = worker_tx.clone();
        thread::spawn(move || {
            run_evdev_hotkey_watcher(initial_cfg, &cfg_rx, &evdev_tx);
        });
    }

    let log_worker_tx = worker_tx.clone();
    thread::spawn(move || {
        run_client_log_watcher(initial_log_path, &log_path_rx, &log_worker_tx);
    });

    if let Some(server) = trigger_server {
        let ipc_tx = worker_tx.clone();
        let ipc_overlay = overlay_handle.clone();
        let ipc_app = app_handle.clone();
        thread::spawn(move || {
            run_trigger_server(&server, &ipc_tx, &ipc_overlay, &ipc_app);
        });
    }

    if let Some(secs) = auto_exit_secs {
        let exit_tx = worker_tx.clone();
        let exit_app = app_handle.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(secs));
            let _ = exit_tx.send(WorkerCommand::Quit);
            exit_app.quit();
        });
    }

    let host_app = app_handle.clone();
    thread::spawn(move || {
        let ext_dir = native_host::discover_chrome_extension_dir();
        let status = match native_host::ensure_chrome_host_registered() {
            Ok(result) if !result.targets.is_empty() => (
                format!(
                    "Auto-registered ({} browser target(s)) → {}",
                    result.targets.len(),
                    result.exe_path.display()
                ),
                false,
            ),
            Ok(_) => (
                "No Chrome/Chromium/Brave config folder found yet (click Register Chrome Host after installing)."
                    .to_owned(),
                false,
            ),
            Err(err) => (format!("Auto-registration failed: {err}"), true),
        };
        host_app.update(move |state, _| {
            state.chrome_host_status = Some(status);
            state.chrome_extension_dir = ext_dir;
        });
    });
}

fn register_portal_shortcuts(mut app: App<AppState>, settings: &AppSettings) -> App<AppState> {
    if let Some(hotkey) = &settings.hotkey_hold {
        app = app.global_shortcut_hold_named(
            hotkey,
            "price-check-hold",
            "Price check PoE 2 item (hold to peek)",
            on_portal_hold_shortcut,
        );
    }
    if let Some(hotkey) = &settings.hotkey_locked {
        app = app.global_shortcut_named(
            hotkey,
            "price-check-locked",
            "Price check PoE 2 item (keep open)",
            on_portal_locked_shortcut,
        );
    }
    if let Some(hotkey) = &settings.hotkey_settings {
        app = app.global_shortcut_named(
            hotkey,
            "open-settings",
            "Open bargain_poe2 settings",
            on_portal_settings_shortcut,
        );
    }
    if let Some(hotkey) = &settings.hotkey_item_search {
        app = app.global_shortcut_named(
            hotkey,
            "item-search",
            "Open bargain_poe2 Economy Search",
            on_portal_item_search_shortcut,
        );
    }
    app
}

enum InstanceAcquire {
    Primary(Option<TriggerServer>),
    AlreadyRunning,
}

fn acquire_daemon_instance() -> InstanceAcquire {
    rune::url_schemes(std::iter::empty::<&str>());
    if !rune::single_instance(APP_INSTANCE_ID) {
        eprintln!("bargain_poe2 is already running; focusing existing instance.");
        return InstanceAcquire::AlreadyRunning;
    }
    match TriggerServer::bind() {
        Ok(server) => InstanceAcquire::Primary(Some(server)),
        Err(err) if err.to_string().contains("already listening") => {
            let _ = send_trigger(&TriggerCommand::Settings);
            rune::release_instance();
            eprintln!("bargain_poe2 is already running; opened settings in existing instance.");
            InstanceAcquire::AlreadyRunning
        }
        Err(err) => {
            eprintln!("bargain_poe2 trigger socket unavailable: {err}");
            InstanceAcquire::Primary(None)
        }
    }
}

fn attach_overlay_handles(overlay: &rune::OverlayHandle<OverlayState>) {
    let overlay_for_state = overlay.clone();
    let overlay_for_waker = overlay.clone();
    #[cfg(windows)]
    let windows_outside = {
        let overlay_for_outside = overlay.clone();
        match bargain_platform::WindowsOutsideWatcher::spawn(OVERLAY_WINDOW_NAME, move || {
            overlay_for_outside.update(|state, _| state.dismiss());
        }) {
            Ok(watcher) => Some(watcher),
            Err(err) => {
                eprintln!("bargain_poe2 outside watcher warning: {err}");
                None
            }
        }
    };
    overlay.update(move |state, _| {
        state.overlay = Some(overlay_for_state);
        #[cfg(windows)]
        {
            state.windows_outside = windows_outside;
        }
        state.icons.attach_waker(std::sync::Arc::new(move || {
            overlay_for_waker.update(|_, _| {});
        }));
    });
}

fn should_open_settings_on_start(
    opts: DaemonOptions,
    settings: &AppSettings,
    has_poesessid: bool,
    is_first_run: bool,
) -> bool {
    opts.open_settings
        || ((is_first_run || (!has_poesessid && !settings.setup_dismissed))
            && !opts.demo_item
            && !opts.show_on_start
            && opts.auto_exit_secs.is_none())
}

fn build_overlay_state(
    app_handle: rune::AppHandle<AppState>,
    worker_tx: mpsc::Sender<WorkerCommand>,
    settings: &AppSettings,
    has_poesessid: bool,
) -> OverlayState {
    let mut overlay_state = OverlayState::new(Some(app_handle), worker_tx);
    overlay_state.has_poesessid = has_poesessid;
    overlay_state.show_wiki_link = settings.show_wiki_link;
    overlay_state.show_poe2db_link = settings.show_poe2db_link;
    overlay_state.show_coe_link = settings.show_coe_link;
    overlay_state.dark = settings.dark_mode;
    overlay_state.theme.clone_from(&settings.theme);
    overlay_state
}

#[allow(
    clippy::too_many_arguments,
    reason = "helper constructs the Rune Settings App cleanly outside run_daemon"
)]
fn build_settings_app(
    worker_tx: &mpsc::Sender<WorkerCommand>,
    settings: &AppSettings,
    credentials: &TradeCredentials,
    detected_client_txt: Option<String>,
    active_label: String,
    open_on_start: bool,
    use_portal: bool,
) -> App<AppState> {
    let init_tx = worker_tx.clone();
    let init_settings = settings.clone();
    let init_creds = credentials.clone();
    let mut app = App::new(AppSpec {
        poll: Some(on_settings_poll),
        ..AppSpec::new(
            "bargain_poe2 — Settings",
            (860.0, 620.0),
            AppState::placeholder,
            settings_view,
        )
    })
    .init(move || {
        AppState::new(
            init_tx,
            &init_settings,
            &init_creds,
            detected_client_txt,
            active_label,
        )
    })
    .on_reopen(on_app_reopen)
    .keep_running();
    if !open_on_start {
        app = app.windowless();
    }
    if use_portal {
        app = register_portal_shortcuts(app, settings);
    }
    app
}

fn run_daemon(opts: DaemonOptions) -> ExitCode {
    let InstanceAcquire::Primary(trigger_server) = acquire_daemon_instance() else {
        return ExitCode::SUCCESS;
    };

    let (settings, credentials, detected_client_txt, is_first_run) = load_startup_config();
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    let (log_path_tx, log_path_rx) = mpsc::channel::<Option<PathBuf>>();

    let initial_log_path = settings.client_txt_path.as_deref().map(PathBuf::from);
    let has_poesessid = credentials
        .poesessid
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let open_on_start = should_open_settings_on_start(opts, &settings, has_poesessid, is_first_run);

    let hotkey_setup = setup_hotkey_backend(
        &settings,
        opts.enable_portal,
        opts.allow_unfocused,
        &worker_tx,
    );
    let mut app = build_settings_app(
        &worker_tx,
        &settings,
        &credentials,
        detected_client_txt,
        hotkey_setup.active_label,
        open_on_start,
        hotkey_setup.use_portal,
    );

    let app_handle = app.handle();
    let app_for_state = app_handle.clone();
    app_handle.update(move |state, _| {
        state.app = Some(app_for_state);
    });

    let overlay_state = build_overlay_state(
        app_handle.clone(),
        worker_tx.clone(),
        &settings,
        has_poesessid,
    );
    let overlay = app.overlay(build_overlay_spec(), overlay_state);
    attach_overlay_handles(&overlay);

    let tray = if opts.enable_tray {
        spawn_tray(&settings.league, worker_tx.clone(), app_handle.clone())
    } else {
        None
    };

    if opts.demo_item || opts.show_on_start {
        let _ = worker_tx.send(WorkerCommand::ShowDemo);
    }
    if open_on_start || has_poesessid {
        let _ = worker_tx.send(WorkerCommand::FetchLeagues {
            open_picker: false,
            notify: false,
        });
    }

    let overlay_for_ipc = overlay.clone();
    let worker_ctx = WorkerContext {
        overlay,
        app: app_handle.clone(),
        worker_tx: worker_tx.clone(),
        tray,
        log_path_tx,
        hotkeys: hotkey_setup.hotkeys,
        initial_settings: settings,
        initial_credentials: credentials,
        allow_unfocused: opts.allow_unfocused,
    };
    spawn_background_services(
        &worker_tx,
        worker_rx,
        log_path_rx,
        initial_log_path,
        #[cfg(target_os = "linux")]
        hotkey_setup.evdev_start,
        trigger_server,
        worker_ctx,
        &overlay_for_ipc,
        &app_handle,
        opts.auto_exit_secs,
    );

    let result = app.try_run();
    rune::release_instance();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("bargain_poe2 failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let parsed = parse_args(std::env::args().skip(1));
    #[cfg(windows)]
    match &parsed {
        Ok(CliMode::NativeHost) => {}
        Ok(CliMode::Daemon(opts)) => {
            if opts.console {
                bargain_platform::ensure_debug_console();
            }
        }
        _ => {
            let _ = bargain_platform::attach_parent_console();
        }
    }

    match parsed {
        Ok(CliMode::Daemon(opts)) => run_daemon(opts),
        Ok(CliMode::Trigger { cmd, delay_ms }) => run_trigger(&cmd, delay_ms),
        Ok(CliMode::Parse { file }) => run_parse(file.as_ref()),
        Ok(CliMode::Search { league, file }) => run_search(&league, file.as_ref()),
        Ok(CliMode::ImportCurl { file, clipboard }) => run_import_curl(file.as_ref(), clipboard),
        Ok(CliMode::NativeHost) => native_host::run_native_host(),
        Ok(CliMode::InstallChromeHost {
            extension_id,
            binary,
        }) => native_host::run_install_chrome_host(extension_id.as_deref(), binary.as_deref()),
        #[cfg(debug_assertions)]
        Ok(CliMode::Preview {
            view,
            out,
            width,
            height,
            scale,
        }) => crate::preview::run_preview(&view, &out, width, height, scale),
        Ok(CliMode::Probe) => run_probe(),
        Ok(CliMode::Help) => {
            print_help();
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("error: {msg}");
            print_help();
            ExitCode::FAILURE
        }
    }
}
