//! Native `bargain_poe2` Path of Exile 2 price-check overlay daemon.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

mod cli;
mod demo_fixtures;
mod economy_worker;
mod filter_state;
mod icon_cache;
mod item_search;
mod macro_worker;
mod macros;
mod native_host;
mod popup_footer;
mod popup_header;
mod popup_view;
#[cfg(debug_assertions)]
mod preview;
mod query_builder;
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
    AppSettings, HotkeyConfig, HyprlandClient, HyprlandHotkeyManager, SettingsStore,
    TriggerCommand, TriggerServer, check_evdev_keyboards_readable, discover_poe2_client_txt,
    send_trigger,
};
use bargain_trade::{CredentialsStore, TradeCredentials};
use rune::{
    App, AppSpec, ExclusiveZone, GlobalShortcutEvent, KeyEvent, KeyPolicy, OutsideHoleFrame,
    OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec, PointerButton, ShortcutPhase, Tx,
    WaylandLayer,
};

use crate::cli::{
    CliMode, DaemonOptions, parse_args, print_help, run_import_curl, run_parse, run_probe,
    run_search, run_trigger,
};
use crate::popup_view::overlay_view;
use crate::settings_view::settings_view;
use crate::state::{AppState, OverlayState};
use crate::tray::spawn_tray;
use crate::worker::{
    OVERLAY_HEIGHT, OVERLAY_WIDTH, TriggerMode, TriggerSource, WorkerCommand, WorkerContext,
    run_client_log_watcher, run_evdev_hotkey_watcher, run_price_check_worker, run_trigger_server,
};

const APP_INSTANCE_ID: &str = "io.bargain_poe2.app";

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
fn load_startup_config() -> (AppSettings, TradeCredentials, Option<String>) {
    let settings = match SettingsStore::load_default() {
        Ok(Some(s)) => s,
        Ok(None) => AppSettings::default(),
        Err(err) => {
            eprintln!("bargain_poe2 settings load warning: {err}");
            AppSettings::default()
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
    (settings, credentials, detected_client_txt)
}

fn build_overlay_spec() -> OverlaySpec<OverlayState> {
    OverlaySpec::new(
        "bargain_poe2-overlay",
        (OVERLAY_WIDTH, OVERLAY_HEIGHT),
        overlay_view,
    )
    .wayland_layer(WaylandLayer::Overlay)
    .exclusive_zone(ExclusiveZone::Ignore)
    .options(OverlayOptions {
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
    evdev_start: Option<(HotkeyConfig, mpsc::Receiver<HotkeyConfig>)>,
    trigger_server: Option<TriggerServer>,
    worker_ctx: WorkerContext,
    overlay_handle: &rune::OverlayHandle<OverlayState>,
    app_handle: &rune::AppHandle<AppState>,
    auto_exit_secs: Option<u64>,
) {
    thread::spawn(move || {
        run_price_check_worker(&worker_rx, worker_ctx);
    });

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
}

type EvdevStart = (HotkeyConfig, mpsc::Receiver<HotkeyConfig>);

struct HotkeySetup {
    use_portal: bool,
    active_label: String,
    cfg_tx: Option<mpsc::Sender<HotkeyConfig>>,
    evdev_start: Option<EvdevStart>,
    hyprland_hotkeys: Option<HyprlandHotkeyManager>,
}

fn try_setup_hyprland_hotkeys(settings: &AppSettings) -> Option<HyprlandHotkeyManager> {
    let client = HyprlandClient::from_env().ok()?;
    let exe_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(err) => {
            eprintln!("bargain_poe2 hyprland bind skipped (current_exe): {err}");
            return None;
        }
    };
    let mut mgr = match HyprlandHotkeyManager::new(client, &exe_path) {
        Ok(mgr) => mgr,
        Err(err) => {
            eprintln!("bargain_poe2 hyprland bind skipped: {err}");
            return None;
        }
    };
    match mgr.apply_settings(settings) {
        Ok(count) => {
            eprintln!("bargain_poe2 Hyprland IPC hotkeys active ({count} chord(s))");
            Some(mgr)
        }
        Err(err) => {
            eprintln!("bargain_poe2 Hyprland IPC bind failed (falling back): {err}");
            None
        }
    }
}

fn setup_hotkey_backend(settings: &AppSettings, enable_portal: bool) -> HotkeySetup {
    if settings.hotkey_backend == "auto"
        && let Some(mgr) = try_setup_hyprland_hotkeys(settings)
    {
        return HotkeySetup {
            use_portal: false,
            active_label: "Active: Hyprland IPC (dynamic binds — physical & virtual keyboards)"
                .to_owned(),
            cfg_tx: None,
            evdev_start: None,
            hyprland_hotkeys: Some(mgr),
        };
    }

    let evdev_available = check_evdev_keyboards_readable();
    let use_evdev = settings.hotkey_backend == "auto" && evdev_available;
    let use_portal = enable_portal
        && (settings.hotkey_backend == "portal"
            || (settings.hotkey_backend == "auto" && !evdev_available));

    let active_label = if use_evdev {
        "Active: evdev (direct — KDE, GNOME, Sway)".to_owned()
    } else if use_portal {
        "Active: XDG Desktop Portal (restart after changing chords)".to_owned()
    } else if settings.hotkey_backend == "manual" {
        "Active: Manual (compositor bind / CLI trigger)".to_owned()
    } else {
        "Active: Manual (no readable /dev/input keyboards; check `input` group)".to_owned()
    };

    let (cfg_tx, evdev_start) = if use_evdev {
        let (tx, rx) = mpsc::channel::<HotkeyConfig>();
        (Some(tx), Some((HotkeyConfig::from_settings(settings), rx)))
    } else {
        (None, None)
    };

    HotkeySetup {
        use_portal,
        active_label,
        cfg_tx,
        evdev_start,
        hyprland_hotkeys: None,
    }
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
            "Open bargain_poe2 quick Item Search",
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
    overlay.update(move |state, _| {
        state.overlay = Some(overlay_for_state);
        state.icons.attach_waker(std::sync::Arc::new(move || {
            overlay_for_waker.update(|_, _| {});
        }));
    });
}

fn run_daemon(opts: DaemonOptions) -> ExitCode {
    let InstanceAcquire::Primary(trigger_server) = acquire_daemon_instance() else {
        return ExitCode::SUCCESS;
    };

    let (settings, credentials, detected_client_txt) = load_startup_config();
    let (worker_tx, worker_rx) = mpsc::channel::<WorkerCommand>();
    let (log_path_tx, log_path_rx) = mpsc::channel::<Option<PathBuf>>();

    let initial_log_path = settings.client_txt_path.as_deref().map(PathBuf::from);

    let hotkey_setup = setup_hotkey_backend(&settings, opts.enable_portal);
    let init_tx = worker_tx.clone();
    let init_settings = settings.clone();
    let init_creds = credentials.clone();
    let init_detected = detected_client_txt;
    let init_label = hotkey_setup.active_label;

    let mut app = App::new(AppSpec::new(
        "bargain_poe2 — Settings",
        (860.0, 620.0),
        AppState::placeholder,
        settings_view,
    ))
    .init(move || {
        AppState::new(
            init_tx,
            &init_settings,
            &init_creds,
            init_detected,
            init_label,
        )
    })
    .on_reopen(on_app_reopen)
    .keep_running();

    if !opts.open_settings {
        app = app.windowless();
    }
    if hotkey_setup.use_portal {
        app = register_portal_shortcuts(app, &settings);
    }

    let app_handle = app.handle();
    let app_for_state = app_handle.clone();
    app_handle.update(move |state, _| {
        state.app = Some(app_for_state);
    });

    let mut overlay_state = OverlayState::new(Some(app_handle.clone()), worker_tx.clone());
    overlay_state.has_poesessid = credentials
        .poesessid
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    overlay_state.show_wiki_link = settings.show_wiki_link;
    overlay_state.show_poe2db_link = settings.show_poe2db_link;
    overlay_state.show_coe_link = settings.show_coe_link;
    overlay_state.dark = settings.dark_mode;
    overlay_state.theme.clone_from(&settings.theme);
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

    let overlay_for_ipc = overlay.clone();
    let worker_ctx = WorkerContext {
        overlay,
        app: app_handle.clone(),
        worker_tx: worker_tx.clone(),
        tray,
        log_path_tx,
        hotkey_cfg_tx: hotkey_setup.cfg_tx,
        hyprland_hotkeys: hotkey_setup.hyprland_hotkeys,
        initial_settings: settings,
        initial_credentials: credentials,
        allow_unfocused: opts.allow_unfocused,
    };
    spawn_background_services(
        &worker_tx,
        worker_rx,
        log_path_rx,
        initial_log_path,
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
    match parse_args(std::env::args().skip(1)) {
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
