//! Command-line parsing and non-GUI subcommands (`trigger`, `probe`, `parse`, `search`).

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use bargain_parser::parse_item_default;
use bargain_platform::{
    ClipboardBackend, HyprlandClient, TriggerCommand, WaylandClipboard, X11Clipboard,
    check_uinput_writable, detect_gamescope, discover_poe2_client_txt, find_running_gamescope_poe2,
    is_poe2_window, send_trigger,
};
use bargain_trade::{CredentialsStore, TradeClient, TradeError, parse_curl_credentials};

use crate::query_builder::build_search_request;

/// Daemon startup flags for `bargain_poe2`.
#[allow(
    clippy::struct_excessive_bools,
    reason = "CLI boolean flags map directly to independent daemon startup switches"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaemonOptions {
    pub show_on_start: bool,
    pub open_settings: bool,
    pub demo_item: bool,
    pub enable_tray: bool,
    pub auto_exit_secs: Option<u64>,
    pub enable_portal: bool,
    pub allow_unfocused: bool,
}

/// Top-level CLI mode selected before launching the Rune event loop.
#[derive(Clone, Debug, PartialEq)]
pub enum CliMode {
    Daemon(DaemonOptions),
    Trigger {
        cmd: TriggerCommand,
        delay_ms: Option<u64>,
    },
    Parse {
        file: Option<PathBuf>,
    },
    Search {
        league: String,
        file: Option<PathBuf>,
    },
    ImportCurl {
        file: Option<PathBuf>,
        clipboard: bool,
    },
    NativeHost,
    InstallChromeHost {
        extension_id: Option<String>,
        binary: Option<PathBuf>,
    },
    #[cfg(debug_assertions)]
    Preview {
        view: String,
        out: PathBuf,
        width: f32,
        height: f32,
        scale: f32,
    },
    Probe,
    Help,
}

/// Parses process arguments into a [`CliMode`].
///
/// # Errors
/// Returns a user-facing usage error message for unknown flags or arguments.
pub fn parse_args<I>(args: I) -> Result<CliMode, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Ok(CliMode::Daemon(DaemonOptions {
            show_on_start: false,
            open_settings: false,
            demo_item: false,
            enable_tray: true,
            auto_exit_secs: None,
            enable_portal: true,
            allow_unfocused: false,
        }));
    };

    match first.as_str() {
        "trigger" => {
            let Some(raw_cmd) = iter.next() else {
                return Err(
                    "missing trigger command (expected: price-check | item-search | toggle | settings | ping | quit)"
                        .into(),
                );
            };
            let Some(cmd) = TriggerCommand::parse(&raw_cmd) else {
                return Err(format!(
                    "unknown trigger command `{raw_cmd}` (expected: price-check | item-search | toggle | settings | ping | quit)"
                ));
            };
            let mut delay_ms = None;
            while let Some(flag) = iter.next() {
                match flag.as_str() {
                    "--delay-ms" => {
                        let raw = iter
                            .next()
                            .ok_or_else(|| "missing value after --delay-ms".to_owned())?;
                        let ms = raw
                            .parse::<u64>()
                            .map_err(|_| format!("invalid --delay-ms value `{raw}`"))?;
                        delay_ms = Some(ms);
                    }
                    other => return Err(format!("unknown trigger argument `{other}`")),
                }
            }
            Ok(CliMode::Trigger { cmd, delay_ms })
        }
        "parse" => parse_item_cli_flags(iter),
        "search" => parse_search_cli_flags(iter),
        "import-curl" => parse_import_curl_cli_flags(iter),
        "native-host" => Ok(CliMode::NativeHost),
        arg if arg.starts_with("chrome-extension://") => Ok(CliMode::NativeHost),
        "install-chrome-host" => parse_install_chrome_host_flags(iter),
        #[cfg(debug_assertions)]
        "preview" => parse_preview_cli_flags(iter),
        "probe" => Ok(CliMode::Probe),
        "-h" | "--help" => Ok(CliMode::Help),
        _ => parse_daemon_flags(std::iter::once(first).chain(iter)),
    }
}

fn parse_item_cli_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut file = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--file" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing path after --file".to_owned())?;
                file = Some(PathBuf::from(raw));
            }
            other => return Err(format!("unknown parse argument `{other}`")),
        }
    }
    Ok(CliMode::Parse { file })
}

fn parse_install_chrome_host_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut extension_id = None;
    let mut binary = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--extension-id" => {
                extension_id = Some(
                    iter.next()
                        .ok_or_else(|| "missing value after --extension-id".to_owned())?,
                );
            }
            "--binary" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing path after --binary".to_owned())?;
                binary = Some(PathBuf::from(raw));
            }
            other => return Err(format!("unknown install-chrome-host argument `{other}`")),
        }
    }
    Ok(CliMode::InstallChromeHost {
        extension_id,
        binary,
    })
}

fn parse_import_curl_cli_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut file = None;
    let mut clipboard = false;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--clipboard" => clipboard = true,
            "--file" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing path after --file".to_owned())?;
                file = Some(PathBuf::from(raw));
            }
            other => return Err(format!("unknown import-curl argument `{other}`")),
        }
    }
    Ok(CliMode::ImportCurl { file, clipboard })
}

#[cfg(debug_assertions)]
fn parse_preview_cli_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut view: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut size: Option<(f32, f32)> = None;
    let mut scale: f32 = 2.0;

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--view" => {
                view = Some(
                    iter.next()
                        .ok_or_else(|| "missing value after --view".to_owned())?,
                );
            }
            "--out" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing path after --out".to_owned())?;
                out = Some(PathBuf::from(raw));
            }
            "--size" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing WxH after --size".to_owned())?;
                let (w_s, h_s) = raw
                    .split_once('x')
                    .ok_or_else(|| format!("invalid --size `{raw}` (expected WxH)"))?;
                let w = w_s
                    .parse::<f32>()
                    .map_err(|_| format!("invalid width `{w_s}`"))?;
                let h = h_s
                    .parse::<f32>()
                    .map_err(|_| format!("invalid height `{h_s}`"))?;
                size = Some((w, h));
            }
            "--scale" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing number after --scale".to_owned())?;
                scale = raw
                    .parse::<f32>()
                    .map_err(|_| format!("invalid --scale `{raw}`"))?;
            }
            other => return Err(format!("unknown preview argument `{other}`")),
        }
    }

    let Some(view) = view else {
        return Err("missing required --view <NAME>".into());
    };
    let Some(out) = out else {
        return Err("missing required --out <PATH>".into());
    };
    let (width, height) = match size {
        Some(dims) => dims,
        None => crate::preview::default_preview_size(&view).unwrap_or((520.0, 644.0)),
    };
    Ok(CliMode::Preview {
        view,
        out,
        width,
        height,
        scale,
    })
}

fn parse_search_cli_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut league = None;
    let mut file = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--league" => {
                league = Some(
                    iter.next()
                        .ok_or_else(|| "missing value after --league".to_owned())?,
                );
            }
            "--file" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing path after --file".to_owned())?;
                file = Some(PathBuf::from(raw));
            }
            other => return Err(format!("unknown search argument `{other}`")),
        }
    }
    let Some(league) = league else {
        return Err("missing required --league <NAME>".into());
    };
    Ok(CliMode::Search { league, file })
}

fn parse_daemon_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut opts = DaemonOptions {
        show_on_start: false,
        open_settings: false,
        demo_item: false,
        enable_tray: true,
        auto_exit_secs: None,
        enable_portal: true,
        allow_unfocused: false,
    };

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--show-on-start" => opts.show_on_start = true,
            "--open-settings" => opts.open_settings = true,
            "--demo-item" => opts.demo_item = true,
            "--no-tray" => opts.enable_tray = false,
            "--no-portal" => opts.enable_portal = false,
            "--allow-unfocused" => opts.allow_unfocused = true,
            "--auto-exit-secs" => {
                let raw = iter
                    .next()
                    .ok_or_else(|| "missing value after --auto-exit-secs".to_owned())?;
                let secs = raw
                    .parse::<u64>()
                    .map_err(|_| format!("invalid --auto-exit-secs value `{raw}`"))?;
                opts.auto_exit_secs = Some(secs);
            }
            "-h" | "--help" => return Ok(CliMode::Help),
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    Ok(CliMode::Daemon(opts))
}

/// Prints short CLI usage help to stderr.
pub fn print_help() {
    eprintln!(
        "usage:\n  bargain_poe2 [--show-on-start] [--demo-item] [--open-settings] [--no-tray] [--auto-exit-secs N] [--no-portal] [--allow-unfocused]\n  bargain_poe2 trigger <price-check|item-search|toggle|settings|ping|quit> [--delay-ms N]\n  bargain_poe2 import-curl [--clipboard | --file PATH]\n  bargain_poe2 install-chrome-host [--extension-id ID] [--binary PATH]\n  bargain_poe2 native-host\n  bargain_poe2 parse [--file PATH]\n  bargain_poe2 search --league <NAME> [--file PATH]\n  bargain_poe2 preview --view <settings|popup|popup-currency|popup-unique|toast> --out <PATH> [--size WxH] [--scale S]  (debug builds)\n  bargain_poe2 probe"
    );
}

/// Imports `POESESSID`, `cf_clearance`, and `User-Agent` from a `Copy as cURL` command.
pub fn run_import_curl(file: Option<&PathBuf>, clipboard: bool) -> ExitCode {
    let raw = if clipboard {
        match WaylandClipboard::new().and_then(|mut clip| clip.read_text()) {
            Ok(Some(text)) => text,
            Ok(None) => {
                eprintln!("import-curl failed: clipboard is empty");
                return ExitCode::FAILURE;
            }
            Err(err) => {
                eprintln!("import-curl failed: clipboard read error: {err}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match read_item_input(file) {
            Ok(text) => text,
            Err(err) => {
                eprintln!("import-curl failed: {err}");
                return ExitCode::FAILURE;
            }
        }
    };

    let parsed = match parse_curl_credentials(&raw) {
        Ok(creds) => creds,
        Err(err) => {
            eprintln!("import-curl failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    let existing = match CredentialsStore::load_default() {
        Ok(Some(c)) => c,
        Ok(None) => bargain_trade::TradeCredentials::default(),
        Err(err) => {
            eprintln!("credentials load warning: {err}");
            bargain_trade::TradeCredentials::default()
        }
    };
    let merged = bargain_trade::TradeCredentials {
        poesessid: parsed.poesessid.or(existing.poesessid),
        cf_clearance: parsed.cf_clearance.or(existing.cf_clearance),
        user_agent: parsed.user_agent,
    };
    if let Err(err) = CredentialsStore::save_default(&merged) {
        eprintln!("failed to save credentials: {err}");
        return ExitCode::FAILURE;
    }

    let leagues_count = TradeClient::new(merged.clone()).ok().and_then(|client| {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        rt.block_on(client.fetch_leagues()).ok().map(|l| l.len())
    });

    let sess_state = if merged.poesessid.is_some() {
        "set"
    } else {
        "unset"
    };
    let cf_state = if merged.cf_clearance.is_some() {
        "set"
    } else {
        "unset"
    };
    match leagues_count {
        Some(n) => {
            println!(
                "credentials saved (POESESSID={sess_state}, cf_clearance={cf_state}, leagues={n})"
            );
        }
        None => println!("credentials saved (POESESSID={sess_state}, cf_clearance={cf_state})"),
    }
    ExitCode::SUCCESS
}

/// Worker body: reads item text from a file or stdin outside the UI event loop.
fn read_item_input(file: Option<&PathBuf>) -> Result<String, String> {
    if let Some(path) = file {
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}", path.display()))
    } else {
        let mut buf = String::new();
        std::io::stdin()
            .take(256 * 1024)
            .read_to_string(&mut buf)
            .map_err(|err| format!("read stdin: {err}"))?;
        Ok(buf)
    }
}

/// Parses a PoE 2 item from `--file` or stdin and prints JSON output.
pub fn run_parse(file: Option<&PathBuf>) -> ExitCode {
    let raw = match read_item_input(file) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("parse failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    match parse_item_default(&raw) {
        Ok(item) => match serde_json::to_string_pretty(&item) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("serialize failed: {err}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            eprintln!("parse failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Parses a PoE 2 item, builds a `trade2` query, and prints listings or browser fallback.
pub fn run_search(league: &str, file: Option<&PathBuf>) -> ExitCode {
    let raw = match read_item_input(file) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("search failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let item = match parse_item_default(&raw) {
        Ok(item) => item,
        Err(err) => {
            eprintln!("parse failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let request = build_search_request(&item);
    let creds = match CredentialsStore::load_default() {
        Ok(Some(c)) => c,
        Ok(None) => bargain_trade::TradeCredentials::default(),
        Err(err) => {
            eprintln!("credentials load failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let client = match TradeClient::new(creds) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("trade client init failed: {err}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("tokio runtime init failed: {err}");
            return ExitCode::FAILURE;
        }
    };

    match runtime.block_on(client.search_and_fetch(league, &request, 10)) {
        Ok(result) => match serde_json::to_string_pretty(&result) {
            Ok(json) => {
                println!("{json}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("serialize failed: {err}");
                ExitCode::FAILURE
            }
        },
        Err(TradeError::CloudflareChallenge { search_url }) => {
            eprintln!("Cloudflare challenge (HTTP 403). Open in browser:");
            if let Some(url) = search_url {
                eprintln!("  {url}");
            }
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("search failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Worker body: sleeps `delay_ms` before sending a CLI trigger outside the UI event loop.
fn sleep_before_trigger(delay_ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
}

/// Sends a trigger command to the running daemon and prints the response.
pub fn run_trigger(cmd: &TriggerCommand, delay_ms: Option<u64>) -> ExitCode {
    if let Some(ms) = delay_ms
        && ms > 0
    {
        sleep_before_trigger(ms);
    }
    match send_trigger(cmd) {
        Ok(reply) => {
            println!("{reply}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("trigger failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Prints live platform diagnostics for Hyprland, `/dev/uinput`, Gamescope, and Steam.
pub fn run_probe() -> ExitCode {
    match check_uinput_writable() {
        Ok(()) => println!("uinput: writable"),
        Err(err) => println!("uinput: {err}"),
    }

    match HyprlandClient::from_env() {
        Ok(client) => {
            println!("hyprland_socket: {}", client.socket_path().display());
            match client.cursor_pos() {
                Ok(pos) => println!("cursorpos: ({}, {})", pos.x, pos.y),
                Err(err) => println!("cursorpos: {err}"),
            }
            match client.monitors() {
                Ok(monitors) => {
                    for mon in &monitors {
                        println!(
                            "monitor: id={} name={} pos=({},{}) size={}x{} scale={} focused={}",
                            mon.id,
                            mon.name,
                            mon.x,
                            mon.y,
                            mon.width,
                            mon.height,
                            mon.scale,
                            mon.focused
                        );
                    }
                }
                Err(err) => println!("monitors: {err}"),
            }
            match client.active_window() {
                Ok(Some(win)) => {
                    println!(
                        "activewindow: class={} title={:?} pid={} xwayland={} fullscreen={} poe2={}",
                        win.class,
                        win.title,
                        win.pid,
                        win.xwayland,
                        win.fullscreen,
                        is_poe2_window(&win)
                    );
                    if let Ok(pid) = u32::try_from(win.pid) {
                        match detect_gamescope(pid) {
                            Ok(Some(gs)) => println!(
                                "gamescope: detected pid={} inner_display={:?} poe2_pid={:?}",
                                gs.gamescope_pid, gs.inner_display, gs.poe2_pid
                            ),
                            Ok(None) => println!("gamescope: none"),
                            Err(err) => println!("gamescope: {err}"),
                        }
                    }
                }
                Ok(None) => println!("activewindow: none"),
                Err(err) => println!("activewindow: {err}"),
            }
        }
        Err(err) => println!("hyprland: {err}"),
    }

    if let Some(gs) = find_running_gamescope_poe2() {
        println!(
            "running_gamescope_poe2: pid={} headless={} inner_display={:?} poe2_pid={:?}",
            gs.gamescope_pid, gs.headless, gs.inner_display, gs.poe2_pid
        );
        if let Some(display) = &gs.inner_display {
            let mut x11 = X11Clipboard::new(display.clone());
            match x11.read_text() {
                Ok(Some(text)) => println!(
                    "gamescope_x11_clipboard ({display}): readable ({} bytes)",
                    text.len()
                ),
                Ok(None) => println!("gamescope_x11_clipboard ({display}): readable (empty)"),
                Err(err) => println!("gamescope_x11_clipboard ({display}): {err}"),
            }
        }
    } else {
        println!("running_gamescope_poe2: none");
    }

    let candidates = discover_poe2_client_txt();
    if candidates.is_empty() {
        println!("steam_client_txt: none found");
    } else {
        for path in candidates {
            println!(
                "steam_client_txt: {} (exists={})",
                path.display(),
                path.exists()
            );
        }
    }

    ExitCode::SUCCESS
}
