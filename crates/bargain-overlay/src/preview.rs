//! Dev-mode headless PNG renderer for inspecting Rune views without opening Wayland windows.

use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc;

use rune::render::cpu_boot::{self, Target};
use rune::{Env, Pixels, Runtime};

use crate::macros::{RegexHotkeyRow, SettingsTab, recorder_from_spec};
use crate::popup_view::{TOAST_HEIGHT, TOAST_WIDTH, overlay_view};
use crate::settings_view::settings_view;
use crate::state::{
    AppState, OverlayState, PriceCheckPhase, sample_demo_active, sample_demo_currency,
    sample_demo_unique,
};

/// Returns default `(width, height)` in logical points for a named preview view.
#[must_use]
pub fn default_preview_size(view: &str) -> Option<(f32, f32)> {
    match view {
        "settings"
        | "settings-collapsed"
        | "settings-onboarding"
        | "settings-shortcuts"
        | "settings-chat"
        | "settings-regex"
        | "settings-account" => Some((860.0, 620.0)),
        "popup" | "popup-fractured" | "popup-levels" | "popup-base" | "popup-waystone" => {
            Some((520.0, 680.0))
        }
        "popup-item-search" => Some((
            crate::item_search::ITEM_SEARCH_WIDTH,
            crate::item_search::ITEM_SEARCH_HEIGHT,
        )),
        "popup-currency" => Some((520.0, 285.0)),
        "popup-unique" => Some((520.0, 750.0)),
        "toast" => Some((TOAST_WIDTH, TOAST_HEIGHT)),
        v if v.starts_with("settings-theme:") => Some((860.0, 620.0)),
        v if v.starts_with("popup-theme:") => Some((520.0, 680.0)),
        _ => None,
    }
}

fn render_settings_preview(
    view: &str,
    width: f32,
    height: f32,
    scale: f32,
) -> Option<Result<Vec<u8>, String>> {
    let mut state = preview_settings_state();
    match view {
        "settings" => {
            state.active_tab = SettingsTab::General;
            state.setup_dismissed = true;
            state.has_poesessid = true;
        }
        "settings-collapsed" => {
            state.active_tab = SettingsTab::General;
            state.sidebar.open = false;
            state.setup_dismissed = true;
            state.has_poesessid = true;
        }
        "settings-onboarding" => {
            state.active_tab = SettingsTab::General;
            state.setup_dismissed = false;
            state.has_poesessid = false;
            state.league = rune::TextEdit::new("Standard");
            state.chrome_extension_dir = Some(std::path::PathBuf::from("extensions/chrome-sync"));
        }
        "settings-themes" => {
            state.active_tab = SettingsTab::General;
            state.theme_selector.open(&state.theme);
        }
        "settings-shortcuts" => {
            state.active_tab = SettingsTab::Shortcuts;
        }
        "settings-chat" => {
            state.active_tab = SettingsTab::ChatCommands;
        }
        "settings-regex" => return Some(render_regex_preview(width, height, scale)),
        "settings-account" => {
            state.active_tab = SettingsTab::Account;
            state.setup_dismissed = true;
            state.chrome_extension_dir = Some(std::path::PathBuf::from("extensions/chrome-sync"));
            state.chrome_host_status = Some((
                r"Auto-registered (5 browser target(s)) → C:\Tools\bargain_poe2.exe".to_owned(),
                false,
            ));
        }
        _ => return None,
    }
    Some(render_view(state, settings_view, width, height, scale))
}

/// Renders a single Rune view offscreen via `cpu_boot` and writes a PNG file to `out`.
pub fn run_preview(view: &str, out: &Path, width: f32, height: f32, scale: f32) -> ExitCode {
    let png = if let Some(rendered) = render_settings_preview(view, width, height, scale) {
        rendered
    } else {
        match view {
            v if v.starts_with("settings-theme:") => render_theme_preview(
                v.trim_start_matches("settings-theme:"),
                true,
                width,
                height,
                scale,
            ),
            v if v.starts_with("popup-theme:") => render_theme_preview(
                v.trim_start_matches("popup-theme:"),
                false,
                width,
                height,
                scale,
            ),
            "popup" => {
                let active = sample_demo_active("Conquerors of Wraeclast", "securable");
                render_overlay(
                    PriceCheckPhase::Active(Box::new(active)),
                    width,
                    height,
                    scale,
                )
            }
            "popup-fractured" => render_fractured_preview(width, height, scale),
            "popup-levels" => render_levels_preview(width, height, scale),
            "popup-base" => render_base_preview(width, height, scale),
            "popup-waystone" => render_waystone_preview(width, height, scale),
            "popup-item-search" => render_item_search_preview(width, height, scale),
            "popup-currency" => {
                let active = sample_demo_currency("Conquerors of Wraeclast");
                render_overlay(
                    PriceCheckPhase::Active(Box::new(active)),
                    width,
                    height,
                    scale,
                )
            }
            "popup-unique" => render_unique_icons_preview(width, height, scale),
            "toast" => render_overlay(
                PriceCheckPhase::NoItem {
                    detail: "No item under cursor".to_owned(),
                },
                width,
                height,
                scale,
            ),
            other => {
                eprintln!(
                    "unknown preview view `{other}` (expected: settings | settings-onboarding | settings-chat | settings-regex | settings-account | popup | popup-currency | popup-unique | toast)"
                );
                return ExitCode::FAILURE;
            }
        }
    };

    match png.and_then(|bytes| write_preview_png(out, &bytes)) {
        Ok(()) => {
            println!(
                "wrote preview {} ({width}x{height} @ {scale}x)",
                out.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("preview failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn render_fractured_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    const RAW_FRACTURED: &str = r"Item Class: Body Armours
Rarity: Rare
Fate Shell
Slipstrike Vest
--------
Quality: +20% (augmented)
Evasion Rating: 412 (augmented)
Energy Shield: 164 (augmented)
--------
Requires: Level 65, 86 Dex, 54 Int
--------
Item Level: 81
--------
{ Fractured Prefix Modifier Tier: 1 — Life }
+118(110-129) to maximum Life
{ Prefix Modifier Tier: 2 — Defences }
+84(74-91)% increased Evasion and Energy Shield
{ Suffix Modifier Tier: 2 — Resistance }
+38(36-40)% to Cold Resistance
{ Suffix Modifier Tier: 3 — Resistance }
+29(26-30)% to Chaos Resistance
--------
Fractured Item";
    let item = bargain_parser::parse_item_default(RAW_FRACTURED)
        .map_err(|err| format!("fractured demo parse failed: {err}"))?;
    let active = crate::state::ActiveCheck::new(
        item,
        RAW_FRACTURED.to_owned(),
        "Conquerors of Wraeclast".to_owned(),
        32,
        0.9,
        "securable",
        "exalted".to_owned(),
        bargain_parser::PreselectMode::Smart,
        None,
    );
    render_overlay(
        PriceCheckPhase::Active(Box::new(active)),
        width,
        height,
        scale,
    )
}

fn render_levels_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    let mut active = sample_demo_active("Conquerors of Wraeclast", "securable");
    active.item_filters.ilvl.mode = crate::state::ModFilterMode::Include;
    active.item_filters.ilvl.max_edit = rune::TextEdit::new("82");
    active.item_filters.req_lvl.mode = crate::state::ModFilterMode::Include;
    active.item_filters.exact_values = true;
    active.item_filters.min_roll_tolerance = 1.0;
    for row in &mut active.mods {
        row.apply_tolerance(1.0);
    }
    render_overlay(
        PriceCheckPhase::Active(Box::new(active)),
        width,
        height,
        scale,
    )
}

fn sample_item_search_entries() -> Vec<bargain_trade::EconomyEntry> {
    use bargain_trade::{EconomyEntry, EconomySource};

    vec![
        EconomyEntry {
            name: "Divine Orb".into(),
            base_type: None,
            category: "Currency".into(),
            source: EconomySource::PoeNinja,
            chaos_value: 24.0,
            exalted_value: 180.0,
            divine_value: 1.0,
            sparkline: vec![0.92, 0.95, 0.98, 1.0, 1.02, 1.0],
            sparkline_days: Some(7),
            change_pct: Some(8.7),
            volume: Some(250_000.0),
            volume_currency: Some("exalted".into()),
            details_url: None,
            icon_url: Some(
                "https://assets.poe.ninja/poe2/items/stackablecurrency/divine.webp".into(),
            ),
        },
        EconomyEntry {
            name: "Byrnabas".into(),
            base_type: Some("Wide Belt".into()),
            category: "Unique accessory".into(),
            source: EconomySource::Poe2Scout,
            chaos_value: 2.0,
            exalted_value: 28.0,
            divine_value: 0.15,
            sparkline: vec![34.0, 32.0, 30.0, 29.0, 28.0],
            sparkline_days: Some(6),
            change_pct: Some(-17.6),
            volume: Some(142.0),
            volume_currency: None,
            details_url: None,
            icon_url: Some("https://web.poecdn.com/gen/image/preview/byrnabas.png".into()),
        },
        EconomyEntry {
            name: "Perfect Jeweller's Orb".into(),
            base_type: None,
            category: "Currency".into(),
            source: EconomySource::PoeNinja,
            chaos_value: 18.0,
            exalted_value: 135.0,
            divine_value: 0.75,
            sparkline: vec![120.0, 128.0, 130.0, 132.0, 135.0],
            sparkline_days: Some(7),
            change_pct: Some(12.5),
            volume: Some(12_000.0),
            volume_currency: Some("exalted".into()),
            details_url: None,
            icon_url: Some(
                "https://assets.poe.ninja/poe2/items/stackablecurrency/jeweller.webp".into(),
            ),
        },
        EconomyEntry {
            name: "Astramentis".into(),
            base_type: Some("Stellar Amulet".into()),
            category: "Unique accessory".into(),
            source: EconomySource::Poe2Scout,
            chaos_value: 1440.0,
            exalted_value: 10800.0,
            divine_value: 60.0,
            sparkline: vec![52.0, 55.0, 58.0, 61.0, 60.0],
            sparkline_days: Some(7),
            change_pct: Some(15.4),
            volume: Some(18.0),
            volume_currency: None,
            details_url: None,
            icon_url: Some("https://web.poecdn.com/gen/image/preview/astramentis.png".into()),
        },
        EconomyEntry {
            name: "Fracturing Orb".into(),
            base_type: None,
            category: "Currency".into(),
            source: EconomySource::PoeNinja,
            chaos_value: 40.0,
            exalted_value: 300.0,
            divine_value: 1.67,
            sparkline: vec![1.5, 1.6, 1.55, 1.65, 1.67],
            sparkline_days: Some(7),
            change_pct: Some(11.3),
            volume: Some(5_000.0),
            volume_currency: Some("exalted".into()),
            details_url: None,
            icon_url: Some(
                "https://assets.poe.ninja/poe2/items/stackablecurrency/fracturing.webp".into(),
            ),
        },
    ]
    .into_iter()
    .chain(sample_extra_search_entries())
    .collect()
}

fn sample_extra_search_entries() -> Vec<bargain_trade::EconomyEntry> {
    use bargain_trade::{EconomyEntry, EconomySource};

    vec![
        EconomyEntry {
            name: "Greater Essence of Electricity".into(),
            base_type: None,
            category: "Essences".into(),
            source: EconomySource::PoeNinja,
            chaos_value: 3.5,
            exalted_value: 42.0,
            divine_value: 0.23,
            sparkline: vec![38.0, 40.0, 41.0, 42.0],
            sparkline_days: Some(7),
            change_pct: Some(10.5),
            volume: Some(1_200.0),
            volume_currency: Some("exalted".into()),
            details_url: None,
            icon_url: Some(
                "https://assets.poe.ninja/poe2/items/essences/greater-electricity.webp".into(),
            ),
        },
        EconomyEntry {
            name: "Exalted Orb".into(),
            base_type: None,
            category: "Currency".into(),
            source: EconomySource::PoeNinja,
            chaos_value: 0.13,
            exalted_value: 1.0,
            divine_value: 0.0056,
            sparkline: vec![1.0, 1.0, 1.0, 1.0],
            sparkline_days: Some(7),
            change_pct: Some(0.0),
            volume: Some(900_000.0),
            volume_currency: Some("exalted".into()),
            details_url: None,
            icon_url: Some(
                "https://assets.poe.ninja/poe2/items/stackablecurrency/exalted.webp".into(),
            ),
        },
        EconomyEntry {
            name: "Chaos Orb".into(),
            base_type: None,
            category: "Currency".into(),
            source: EconomySource::PoeNinja,
            chaos_value: 1.0,
            exalted_value: 7.5,
            divine_value: 0.042,
            sparkline: vec![7.0, 7.2, 7.4, 7.5],
            sparkline_days: Some(7),
            change_pct: Some(7.1),
            volume: Some(400_000.0),
            volume_currency: Some("exalted".into()),
            details_url: None,
            icon_url: Some(
                "https://assets.poe.ninja/poe2/items/stackablecurrency/chaos.webp".into(),
            ),
        },
    ]
}

fn render_item_search_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    let snap = bargain_trade::EconomySnapshot {
        league: "Conquerors of Wraeclast".into(),
        updated_at_unix: bargain_trade::now_unix_secs(),
        divine_to_exalted: 180.0,
        divine_to_chaos: 24.0,
        ninja_count: 3,
        scout_count: 2,
        entries: sample_item_search_entries(),
    };
    let (tx, _rx) = mpsc::channel();
    let mut state = OverlayState::new(None, tx);
    state.popup_height = height;
    for (url, rgb) in [
        (
            "https://assets.poe.ninja/poe2/items/stackablecurrency/divine.webp",
            [225, 195, 120],
        ),
        (
            "https://web.poecdn.com/gen/image/preview/byrnabas.png",
            [185, 110, 60],
        ),
        (
            "https://assets.poe.ninja/poe2/items/stackablecurrency/jeweller.webp",
            [160, 175, 220],
        ),
        (
            "https://web.poecdn.com/gen/image/preview/astramentis.png",
            [140, 200, 240],
        ),
        (
            "https://assets.poe.ninja/poe2/items/stackablecurrency/fracturing.webp",
            [195, 155, 85],
        ),
        (
            "https://assets.poe.ninja/poe2/items/essences/greater-electricity.webp",
            [105, 185, 240],
        ),
        (
            "https://assets.poe.ninja/poe2/items/stackablecurrency/exalted.webp",
            [235, 180, 70],
        ),
        (
            "https://assets.poe.ninja/poe2/items/stackablecurrency/chaos.webp",
            [210, 145, 95],
        ),
    ] {
        state
            .icons
            .insert_pixels(url.into(), sample_orb_pixels(rgb));
    }
    state.economy_snapshot = Some(std::sync::Arc::new(snap));
    state.phase = PriceCheckPhase::ItemSearch(Box::new(crate::item_search::ItemSearchState::new(
        "Conquerors of Wraeclast".into(),
        "exalted".into(),
    )));
    render_view(state, overlay_view, width, height, scale)
}

fn render_waystone_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    const RAW_WAYSTONE: &str = r"Item Class: Waystones
Rarity: Rare
Grim Sanctuary
Waystone (Tier 15)
--------
Waystone Tier: 15
Revives Available: 2
Monster Pack Size: +28% (augmented)
Item Rarity: +44% (augmented)
--------
Item Level: 81
--------
Players have 30% reduced Recovery Rate of Life and Energy Shield
Monsters have 30% increased Critical Hit Chance
Area has patches of Burning Ground
Monsters deal 24% extra Damage as Cold";
    let item = bargain_parser::parse_item_default(RAW_WAYSTONE)
        .map_err(|err| format!("waystone demo parse failed: {err}"))?;
    let mut active = crate::state::ActiveCheck::new(
        item,
        RAW_WAYSTONE.to_owned(),
        "Conquerors of Wraeclast".to_owned(),
        28,
        0.9,
        "securable",
        "exalted".to_owned(),
        bargain_parser::PreselectMode::Smart,
        None,
    );
    let browser_url = bargain_trade::trade2_browser_url_with_query(
        &active.league,
        None,
        Some(&active.build_request()),
    );
    active.outcome = crate::state::SearchOutcome::ManualReady { browser_url };
    render_overlay(
        PriceCheckPhase::Active(Box::new(active)),
        width,
        height,
        scale,
    )
}

fn render_base_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    const RAW_BASE: &str = r"Item Class: Body Armours
Rarity: Normal
Slipstrike Vest
--------
Evasion Rating: 175
Energy Shield: 78
--------
Requires: Level 65, 86 Dex, 54 Int
--------
Item Level: 82";
    let item = bargain_parser::parse_item_default(RAW_BASE)
        .map_err(|err| format!("base demo parse failed: {err}"))?;
    let active = crate::state::ActiveCheck::new(
        item,
        RAW_BASE.to_owned(),
        "Conquerors of Wraeclast".to_owned(),
        24,
        0.9,
        "securable",
        "exalted".to_owned(),
        bargain_parser::PreselectMode::Smart,
        None,
    );
    render_overlay(
        PriceCheckPhase::Active(Box::new(active)),
        width,
        height,
        scale,
    )
}

fn render_regex_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    let mut state = preview_settings_state();
    state.active_tab = SettingsTab::RegexHotkeys;
    state.regex_hotkeys = vec![
        RegexHotkeyRow {
            id: "rx_1".into(),
            label: rune::TextEdit::new("Good Waystones"),
            pattern: rune::TextEdit::new(r"!elem|!no regen|!temporal"),
            hotkey: recorder_from_spec(Some("ctrl+f1")),
            paste: true,
        },
        RegexHotkeyRow {
            id: "rx_2".into(),
            label: rune::TextEdit::new("Currency & Uniques"),
            pattern: rune::TextEdit::new("divine|mirror|headhunter"),
            hotkey: recorder_from_spec(None),
            paste: false,
        },
    ];
    render_view(state, settings_view, width, height, scale)
}

fn render_theme_preview(
    theme_id: &str,
    is_settings: bool,
    width: f32,
    height: f32,
    scale: f32,
) -> Result<Vec<u8>, String> {
    if is_settings {
        let mut state = preview_settings_state();
        theme_id.clone_into(&mut state.theme);
        state.active_tab = SettingsTab::General;
        return render_view(state, settings_view, width, height, scale);
    }
    let active = sample_demo_active("Conquerors of Wraeclast", "securable");
    let (tx, _rx) = mpsc::channel();
    let mut state = OverlayState::new(None, tx);
    theme_id.clone_into(&mut state.theme);
    state.popup_height = height;
    state.phase = PriceCheckPhase::Active(Box::new(active));
    render_view(state, overlay_view, width, height, scale)
}

fn preview_settings_state() -> AppState {
    let mut state = AppState::placeholder();
    state.league = rune::TextEdit::new("Conquerors of Wraeclast");
    "645 economy · 511 uniques · updated just now (auto: start & 24h)"
        .clone_into(&mut state.economy_status);
    state
}

fn render_unique_icons_preview(width: f32, height: f32, scale: f32) -> Result<Vec<u8>, String> {
    use bargain_trade::{EconomyEntry, EconomySnapshot, EconomySource};

    let mut active = sample_demo_unique("Conquerors of Wraeclast", "securable");
    let unique_url = "https://web.poecdn.com/gen/image/preview/byrnabas.png".to_owned();
    let exalted_url =
        "https://assets.poe.ninja/poe2/items/stackablecurrency/exalted.webp".to_owned();
    let chaos_url = "https://assets.poe.ninja/poe2/items/stackablecurrency/chaos.webp".to_owned();
    let divine_url = "https://assets.poe.ninja/poe2/items/stackablecurrency/divine.webp".to_owned();
    if let Some(econ) = &mut active.economy {
        econ.icon_url = Some(unique_url.clone());
    }
    let snap = EconomySnapshot {
        league: "Conquerors of Wraeclast".into(),
        updated_at_unix: bargain_trade::now_unix_secs(),
        divine_to_exalted: 180.0,
        divine_to_chaos: 24.0,
        ninja_count: 3,
        scout_count: 1,
        entries: vec![
            EconomyEntry {
                name: "Exalted Orb".into(),
                base_type: None,
                category: "Currency".into(),
                source: EconomySource::PoeNinja,
                chaos_value: 0.13,
                exalted_value: 1.0,
                divine_value: 0.005,
                sparkline: vec![1.0, 1.0],
                sparkline_days: Some(7),
                change_pct: Some(0.0),
                volume: None,
                volume_currency: None,
                details_url: None,
                icon_url: Some(exalted_url.clone()),
            },
            EconomyEntry {
                name: "Chaos Orb".into(),
                base_type: None,
                category: "Currency".into(),
                source: EconomySource::PoeNinja,
                chaos_value: 1.0,
                exalted_value: 7.5,
                divine_value: 0.04,
                sparkline: vec![1.0, 1.0],
                sparkline_days: Some(7),
                change_pct: Some(0.0),
                volume: None,
                volume_currency: None,
                details_url: None,
                icon_url: Some(chaos_url.clone()),
            },
            EconomyEntry {
                name: "Divine Orb".into(),
                base_type: None,
                category: "Currency".into(),
                source: EconomySource::PoeNinja,
                chaos_value: 24.0,
                exalted_value: 180.0,
                divine_value: 1.0,
                sparkline: vec![1.0, 1.0],
                sparkline_days: Some(7),
                change_pct: Some(0.0),
                volume: None,
                volume_currency: None,
                details_url: None,
                icon_url: Some(divine_url.clone()),
            },
        ],
    };
    let (tx, _rx) = mpsc::channel();
    let mut state = OverlayState::new(None, tx);
    state.popup_height = height;
    state.economy_snapshot = Some(std::sync::Arc::new(snap));
    state
        .icons
        .insert_pixels(unique_url, sample_orb_pixels([185, 110, 60]));
    state
        .icons
        .insert_pixels(exalted_url, sample_orb_pixels([200, 175, 120]));
    state
        .icons
        .insert_pixels(chaos_url, sample_orb_pixels([150, 130, 195]));
    state
        .icons
        .insert_pixels(divine_url, sample_orb_pixels([235, 200, 95]));
    state.phase = PriceCheckPhase::Active(Box::new(active));
    render_view(state, overlay_view, width, height, scale)
}

fn sample_orb_pixels(rgb: [u8; 3]) -> rune::Pixels {
    let side: usize = 32;
    let mut rgba = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            #[allow(
                clippy::cast_precision_loss,
                reason = "preview icon coordinates are strictly 0..32"
            )]
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let dist = (dx * dx + dy * dy).sqrt() / 14.0;
            if dist <= 1.0 {
                let shade = (1.15 - dist * 0.65).clamp(0.35, 1.15);
                let rim = if dist > 0.82 { 0.65 } else { 1.0 };
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "RGB channels are clamped to 0..=255 before casting"
                )]
                let chan = |c: u8| ((f32::from(c) * shade * rim).clamp(0.0, 255.0)) as u8;
                rgba.extend_from_slice(&[chan(rgb[0]), chan(rgb[1]), chan(rgb[2]), 255]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    rune::Pixels::from_rgba(32, 32, rgba)
}

fn render_overlay(
    phase: PriceCheckPhase,
    width: f32,
    height: f32,
    scale: f32,
) -> Result<Vec<u8>, String> {
    let (tx, _rx) = mpsc::channel();
    let mut state = OverlayState::new(None, tx);
    state.popup_height = height;
    state.phase = phase;
    render_view(state, overlay_view, width, height, scale)
}

fn render_view<S: 'static>(
    state: S,
    view: fn(&S, &mut rune::Cx<S>) -> rune::El,
    width: f32,
    height: f32,
    scale: f32,
) -> Result<Vec<u8>, String> {
    if !width.is_finite()
        || !height.is_finite()
        || !scale.is_finite()
        || width <= 0.0
        || height <= 0.0
        || scale <= 0.0
    {
        return Err("preview width, height, and scale must be positive finite numbers".into());
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "width, height, and scale are validated positive finite values"
    )]
    let (w_px, h_px) = (
        (width * scale).round().max(1.0) as u32,
        (height * scale).round().max(1.0) as u32,
    );
    let mut rt = Runtime::new(state, view, (width, height), Env::new(true, scale));
    rt.frame(0.0);
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }

    let mut scene = cpu_boot::Scene::new(
        &rt.instances,
        &rt.text.atlas,
        &rt.images,
        (w_px, h_px),
        [0.0; 4],
    );
    let spatial_nodes = rt.spatial_nodes();
    if !spatial_nodes.is_empty() {
        scene = scene.spatial_nodes(spatial_nodes);
    }
    let mut buf = vec![0u8; (w_px as usize) * (h_px as usize) * 4];
    cpu_boot::paint(&scene, &mut Target::new(&mut buf, w_px, h_px), 1)
        .map_err(|err| format!("cpu_boot paint failed: {err:?}"))?;

    // cpu_boot::Target writes BGRA; Pixels::from_rgba expects RGBA.
    for px in buf.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Pixels::from_rgba(w_px, h_px, buf)
        .to_png()
        .map_err(|err| format!("PNG encode failed: {err}"))
}

/// Worker body: writes rendered preview PNG bytes to disk outside the UI event loop.
fn write_preview_png(out: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("create dir {}: {err}", parent.display()))?;
    }
    std::fs::write(out, bytes).map_err(|err| format!("write {}: {err}", out.display()))
}
