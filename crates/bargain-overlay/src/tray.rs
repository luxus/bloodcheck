//! System tray integration via `StatusNotifierItem` (SNI) with graceful fallback.

use std::sync::mpsc::Sender;

use rune::{AppHandle, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};

use crate::state::AppState;
use crate::worker::{TriggerMode, TriggerSource, WorkerCommand};

const ITEM_PRICE_CHECK: &str = "price-check";
const ITEM_SEARCH: &str = "item-search";
const ITEM_TOGGLE: &str = "toggle";
const ITEM_SETTINGS: &str = "settings";
const ITEM_QUIT: &str = "quit";

/// Builds the tray context menu reflecting the active league.
#[must_use]
pub fn build_tray_menu(league: &str) -> Vec<TrayItem> {
    vec![
        TrayItem::Action {
            id: ITEM_PRICE_CHECK.to_owned(),
            label: "Price Check".to_owned(),
            enabled: true,
        },
        TrayItem::Action {
            id: ITEM_SEARCH.to_owned(),
            label: "Economy Search".to_owned(),
            enabled: true,
        },
        TrayItem::Action {
            id: ITEM_TOGGLE.to_owned(),
            label: "Toggle Overlay".to_owned(),
            enabled: true,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: "league".to_owned(),
            label: format!("League: {league}"),
            enabled: false,
        },
        TrayItem::Action {
            id: ITEM_SETTINGS.to_owned(),
            label: "Settings…".to_owned(),
            enabled: true,
        },
        TrayItem::Separator,
        TrayItem::Action {
            id: ITEM_QUIT.to_owned(),
            label: "Quit bargain_poe2".to_owned(),
            enabled: true,
        },
    ]
}

/// Registers the SNI system tray icon, returning `None` if no tray host or D-Bus is available.
pub fn spawn_tray(
    league: &str,
    worker_tx: Sender<WorkerCommand>,
    app: AppHandle<AppState>,
) -> Option<Tray> {
    let icon = make_tray_icon();
    let spec = TraySpec::new("dev.bargain_poe2", "bargain_poe2", icon)
        .tooltip(format!("bargain_poe2 ({league})"))
        .menu(build_tray_menu(league));

    match Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => {
            app.open();
        }
        TrayEvent::Menu(id) => match id.as_str() {
            ITEM_PRICE_CHECK => {
                let _ = worker_tx.send(WorkerCommand::PriceCheck {
                    source: TriggerSource::Tray,
                    mode: TriggerMode::Locked,
                    held_modifiers: Vec::new(),
                });
            }
            ITEM_SEARCH => {
                let _ = worker_tx.send(WorkerCommand::OpenItemSearch);
            }
            ITEM_TOGGLE => {
                let _ = worker_tx.send(WorkerCommand::ToggleOverlay);
            }
            ITEM_SETTINGS => {
                app.open();
            }
            ITEM_QUIT => {
                let _ = worker_tx.send(WorkerCommand::Quit);
                app.quit();
            }
            _ => {}
        },
        _ => {}
    }) {
        Ok(tray) => Some(tray),
        Err(err) => {
            eprintln!("bargain_poe2 tray unavailable (continuing without tray): {err}");
            None
        }
    }
}

fn make_tray_icon() -> TrayIcon {
    TrayIcon::rgba(32, 32, render_diamond_rgba(32)).with_rgba(64, 64, render_diamond_rgba(64))
}

fn render_diamond_rgba(size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size as usize) * (size as usize) * 4];
    let center = (f64::from(size) - 1.0) * 0.5;
    let outer_r = f64::from(size) * 0.42;
    let border_r = f64::from(size) * 0.34;
    let inner_r = f64::from(size) * 0.16;

    for y in 0..size {
        for x in 0..size {
            let dx = (f64::from(x) - center).abs();
            let dy = (f64::from(y) - center).abs();
            let dist = dx + dy;
            let idx = ((y as usize) * (size as usize) + (x as usize)) * 4;
            let rgba = if dist <= inner_r {
                [244, 212, 130, 255]
            } else if dist <= border_r {
                [46, 36, 22, 255]
            } else if dist <= outer_r {
                [196, 154, 76, 255]
            } else {
                [0, 0, 0, 0]
            };
            pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
    pixels
}
