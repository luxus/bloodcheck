//! Command-line parsing and non-GUI subcommands (`trigger`, `probe`).

use std::process::ExitCode;

use bargain_platform::{
    ClipboardBackend, HyprlandClient, TriggerCommand, X11Clipboard, check_uinput_writable,
    detect_gamescope, discover_poe2_client_txt, find_running_gamescope_poe2, is_poe2_window,
    send_trigger,
};

/// Daemon startup flags for the interactive Phase 1 spike overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DaemonOptions {
    pub show_on_start: bool,
    pub auto_exit_secs: Option<u64>,
    pub enable_portal: bool,
    pub allow_unfocused: bool,
}

/// Top-level CLI mode selected before launching the Rune event loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliMode {
    Daemon(DaemonOptions),
    Trigger {
        cmd: TriggerCommand,
        delay_ms: Option<u64>,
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
            auto_exit_secs: None,
            enable_portal: true,
            allow_unfocused: false,
        }));
    };

    match first.as_str() {
        "trigger" => {
            let Some(raw_cmd) = iter.next() else {
                return Err(
                    "missing trigger command (expected: price-check | toggle | ping | quit)".into(),
                );
            };
            let Some(cmd) = TriggerCommand::parse(&raw_cmd) else {
                return Err(format!(
                    "unknown trigger command `{raw_cmd}` (expected: price-check | toggle | ping | quit)"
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
        "probe" => Ok(CliMode::Probe),
        "-h" | "--help" => Ok(CliMode::Help),
        _ => parse_daemon_flags(std::iter::once(first).chain(iter)),
    }
}

fn parse_daemon_flags<I>(mut iter: I) -> Result<CliMode, String>
where
    I: Iterator<Item = String>,
{
    let mut opts = DaemonOptions {
        show_on_start: false,
        auto_exit_secs: None,
        enable_portal: true,
        allow_unfocused: false,
    };

    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--show-on-start" => opts.show_on_start = true,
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
        "usage:\n  bargain_poe2 [--show-on-start] [--auto-exit-secs N] [--no-portal] [--allow-unfocused]\n  bargain_poe2 trigger <price-check|toggle|ping|quit> [--delay-ms N]\n  bargain_poe2 probe"
    );
}

/// Worker body: sleeps `delay_ms` before sending a CLI trigger outside the UI event loop.
fn sleep_before_trigger(delay_ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
}

/// Sends a trigger command to the running daemon and prints the response.
pub fn run_trigger(cmd: TriggerCommand, delay_ms: Option<u64>) -> ExitCode {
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
