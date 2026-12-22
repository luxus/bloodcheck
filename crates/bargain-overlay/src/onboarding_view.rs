//! First-run onboarding modal popup and Chrome extension sync panel for Settings.

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, Paint, Picker, PickerStyle, SettingsRow,
    ShortcutRecorderState, StatusPill, SurfaceLevel, Tone, surface,
};
use rune::{El, ScrollSpec, col, el, row, spacer, text};

use crate::macros::SettingsTab;
use crate::state::AppState;

const MODAL_WIDTH: f32 = 600.0;
const MODAL_RADIUS: f32 = 14.0;
const TRADE2_URL: &str = "https://www.pathofexile.com/trade2";
const CHROME_EXT_ZIP_URL: &str =
    "https://github.com/luxus/bargain_poe2/releases/latest/download/bargain_poe2-chrome-sync.zip";
const CHROME_EXT_GUIDE_URL: &str =
    "https://github.com/luxus/bargain_poe2/tree/main/extensions/chrome-sync#setup";

fn shortcut_label(rec: &ShortcutRecorderState, fallback: &'static str) -> String {
    rec.shortcut()
        .map_or_else(|| fallback.to_owned(), |s| s.to_string().to_uppercase())
}

fn shortcut_chip(p: Paint, key: &str, chord: String, desc: &'static str) -> El {
    let badge = el()
        .px(8.0)
        .py(3.0)
        .fill(p.k.c.surface_weak)
        .radius(p.m.radii.sm)
        .child(text(chord).font(p.tabular(p.description())).color(p.text()));
    col()
        .key(key)
        .gap(3.0)
        .child(row().child(badge))
        .child(text(desc).font(p.meta()).color(p.muted()))
}

fn step_badge(num: &'static str, done: bool, p: Paint) -> El {
    let colors =
        anomaly_rune_ui::PillColors::of(p, if done { Tone::Success } else { Tone::Accent });
    let (top, bottom) = colors.rim;
    el().size(22.0, 22.0)
        .radius(11.0)
        .center()
        .fill(colors.fill)
        .border_gradient(surface::RIM, top, bottom)
        .child(text(num).font(p.strong()).color(colors.ink))
}

fn hairline_rule(key: &str, p: Paint) -> El {
    el().key(key.to_owned())
        .w_full()
        .h(p.hair.max(0.5))
        .fill(p.k.c.border_muted)
}

/// Mounts the centered first-run setup guide modal onto `layer` until dismissed.
pub fn mount_onboarding_modal(state: &AppState, p: Paint, layer: &mut Vec<El>) {
    if state.setup_dismissed || state.theme_selector.open {
        return;
    }

    let scrim = p.k.c.scrim;
    layer.push(
        el().key("onboarding-scrim")
            .role("none")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(scrim.alpha(scrim.a * if p.dark() { 0.72 } else { 0.4 }))
            .a11y_hidden(),
    );

    let mut picker_layer = Vec::new();
    let body = col()
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(8.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(step_session_card(state, p))
        .child(step_league_card(state, p, &mut picker_layer))
        .child(step_shortcuts_card(state, p));

    let dialog = col()
        .key("onboarding-dialog")
        .role("dialog")
        .label("bargain_poe2 quick setup guide")
        .w_full()
        .max_w(MODAL_WIDTH)
        .shrink()
        .min_h(0.0)
        .clip_rounded(MODAL_RADIUS)
        .preserve_focus_on_press(true)
        .child(modal_header(p))
        .child(hairline_rule("onboarding-rule-top", p))
        .child(body)
        .child(hairline_rule("onboarding-rule-foot", p))
        .child(modal_footer(state, p));

    let modal_frame = surface::apply(dialog, p, SurfaceLevel::Overlay, MODAL_RADIUS)
        .modal_tx(true, |s: &mut AppState, _| s.set_setup_dismissed(true));
    layer.push(
        col()
            .key("onboarding-layer")
            .role("none")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .px(24.0)
            .py(14.0)
            .center()
            .child(modal_frame),
    );
    layer.extend(picker_layer);
}

fn modal_header(p: Paint) -> El {
    let close_btn = Button::new("×")
        .key("onboarding-close-x")
        .label("Close setup guide")
        .help("Close setup guide")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .on_press(|s: &mut AppState| s.set_setup_dismissed(true))
        .build(p);

    row()
        .key("onboarding-head")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text("Welcome to bargain_poe2")
                        .font(p.headline())
                        .color(p.text())
                        .wrap()
                        .w_full(),
                )
                .child(
                    text("Quick setup before price checking in Path of Exile 2")
                        .font(p.description())
                        .color(p.muted())
                        .wrap()
                        .w_full(),
                ),
        )
        .child(close_btn)
}

fn option_row(
    key: &'static str,
    title: &'static str,
    description: &'static str,
    actions: El,
    p: Paint,
) -> El {
    row()
        .key(key)
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(10.0)
        .center_y()
        .fill(p.k.c.surface_weak)
        .radius(p.m.radii.md)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(title).font(p.strong()).color(p.text()).w_full())
                .child(
                    text(description)
                        .font(p.meta())
                        .color(p.muted())
                        .wrap()
                        .w_full(),
                ),
        )
        .child(actions)
}

fn session_ext_actions(state: &AppState, p: Paint) -> El {
    row()
        .gap(4.0)
        .center_y()
        .child(
            Button::new("Download")
                .key("onboarding-download-ext")
                .help("Download the Chrome Sync extension zip from GitHub Releases")
                .tone(if state.has_poesessid {
                    ButtonTone::Neutral
                } else {
                    ButtonTone::Primary
                })
                .size(ButtonSize::Small)
                .on_press_tx(|_: &mut AppState, tx| {
                    crate::theme::safe_open_url(tx, CHROME_EXT_ZIP_URL);
                })
                .build(p),
        )
        .child(
            Button::new("Guide")
                .key("onboarding-ext-guide")
                .help("Open Chrome Sync extension setup guide on GitHub")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press_tx(|_: &mut AppState, tx| {
                    crate::theme::safe_open_url(tx, CHROME_EXT_GUIDE_URL);
                })
                .build(p),
        )
}

fn session_curl_actions(p: Paint) -> El {
    row()
        .gap(4.0)
        .center_y()
        .child(
            Button::new("Open trade2")
                .key("onboarding-open-trade")
                .help("Open pathofexile.com/trade2 in your browser")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(|_: &mut AppState, tx| crate::theme::safe_open_url(tx, TRADE2_URL))
                .build(p),
        )
        .child(
            Button::new("Paste cURL")
                .key("onboarding-paste-curl")
                .help("Import POESESSID / cookies from a clipboard cURL command")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(AppState::import_curl_from_clipboard)
                .build(p),
        )
}

fn step_session_card(state: &AppState, p: Paint) -> El {
    let (pill, pill_tip) = if state.has_poesessid {
        (
            StatusPill::new("Connected").tone(Tone::Success),
            "POESESSID cookie is configured",
        )
    } else {
        (
            StatusPill::new("Required").tone(Tone::Warning),
            "POESESSID cookie required for live trade2 queries and Hideout travel",
        )
    };
    let pill = pill
        .key("onboarding-session-pill")
        .compact(true)
        .build(p)
        .help(pill_tip);

    let title_row = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(step_badge("1", state.has_poesessid, p))
        .child(
            text("Connect PoE 2 Session (POESESSID)")
                .font(p.strong())
                .color(p.text()),
        )
        .child(spacer())
        .child(pill);

    let manual_link = row()
        .w_full()
        .gap(4.0)
        .center_y()
        .child(
            text("Or enter POESESSID manually in")
                .font(p.meta())
                .color(p.faint()),
        )
        .child(
            Button::new("PoE 2 Account →")
                .key("onboarding-open-account")
                .help("Jump to Settings → PoE 2 Account")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press(|s: &mut AppState| {
                    s.set_setup_dismissed(true);
                    s.set_active_tab(SettingsTab::Account);
                })
                .build(p),
        );

    let card = col()
        .key("onboarding-step-session")
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(6.0)
        .child(title_row)
        .child(
            text("Required for live trade2 queries and Hideout travel. Choose one option:")
                .font(p.description())
                .color(p.muted())
                .wrap()
                .w_full(),
        )
        .child(option_row(
            "onboarding-opt-chrome",
            "Chrome Sync (recommended)",
            "Installs a local Chrome/Chromium extension that keeps your POESESSID synced automatically.",
            session_ext_actions(state, p),
            p,
        ))
        .child(option_row(
            "onboarding-opt-curl",
            "Manual cURL",
            "Log in on pathofexile.com/trade2, press F12 → Network → right-click a trade2 request → Copy as cURL.",
            session_curl_actions(p),
            p,
        ))
        .child(manual_link);
    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn step_league_card(state: &AppState, p: Paint, picker_layer: &mut Vec<El>) -> El {
    let raw = state.league.text.trim();
    let league_name = if raw.is_empty() { "Standard" } else { raw };
    let is_standard = league_name.eq_ignore_ascii_case("Standard");
    let pill = StatusPill::new(league_name.to_owned())
        .key("onboarding-league-pill")
        .tone(if is_standard {
            Tone::Warning
        } else {
            Tone::Success
        })
        .compact(true)
        .build(p)
        .help("Currently selected PoE 2 league");

    let has_leagues = !state.available_leagues.is_empty();
    let load_label = if state.leagues_loading {
        "Loading…"
    } else if has_leagues {
        "Reload"
    } else {
        "Load Leagues"
    };
    let load_btn = Button::new(load_label)
        .key("onboarding-load-leagues")
        .help("Fetch active PoE 2 leagues from trade2")
        .tone(if is_standard && !has_leagues {
            ButtonTone::Primary
        } else {
            ButtonTone::Neutral
        })
        .size(ButtonSize::Small)
        .disabled(state.leagues_loading)
        .on_press(AppState::request_fetch_leagues_in_guide)
        .build(p);

    let controls = if has_leagues {
        let options = state.league_picker_options();
        let current = if raw.is_empty() { None } else { Some(raw) };
        let picker = Picker::new(
            "onboarding-league-picker",
            &options,
            current,
            &state.onboarding_league_picker,
            |s: &mut AppState| &mut s.onboarding_league_picker,
        )
        .style(PickerStyle::Field)
        .width(188.0)
        .label("Active league")
        .on_choose(|s: &mut AppState, id, _| s.select_league(id))
        .build(p, picker_layer);
        row().gap(6.0).center_y().child(picker).child(load_btn)
    } else {
        load_btn
    };

    let card = col()
        .key("onboarding-step-league")
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(step_badge("2", !is_standard, p))
                .child(
                    text("Select Your Active League")
                        .font(p.strong())
                        .color(p.text()),
                )
                .child(spacer())
                .child(pill),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    el().grow(1.0).min_w(0.0).child(
                        text("Pick the active PoE 2 league so trade searches and economy prices match.")
                            .font(p.description())
                            .color(p.muted())
                            .wrap()
                            .w_full(),
                    ),
                )
                .child(controls),
        );
    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn step_shortcuts_card(state: &AppState, p: Paint) -> El {
    let chips = row()
        .w_full()
        .gap(16.0)
        .flex_wrap()
        .child(shortcut_chip(
            p,
            "guide-key-hold",
            shortcut_label(&state.hotkey_hold, "CTRL+D"),
            "Hold to peek",
        ))
        .child(shortcut_chip(
            p,
            "guide-key-locked",
            shortcut_label(&state.hotkey_locked, "CTRL+ALT+D"),
            "Keep open / filter",
        ))
        .child(shortcut_chip(
            p,
            "guide-key-search",
            shortcut_label(&state.hotkey_item_search, "CTRL+SPACE"),
            "Economy Search",
        ))
        .child(shortcut_chip(
            p,
            "guide-key-settings",
            shortcut_label(&state.hotkey_settings, "CTRL+ALT+S"),
            "Open Settings",
        ));

    let customize_btn = Button::new("Customize in Shortcuts →")
        .key("onboarding-open-shortcuts")
        .help("Jump to Settings → Shortcuts to change or disable hotkeys")
        .tone(ButtonTone::Ghost)
        .size(ButtonSize::Small)
        .on_press(|s: &mut AppState| {
            s.set_setup_dismissed(true);
            s.set_active_tab(SettingsTab::Shortcuts);
        })
        .build(p);

    let card = col()
        .key("onboarding-step-shortcuts")
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(step_badge("3", true, p))
                .child(text("In-Game Shortcuts").font(p.strong()).color(p.text()))
                .child(spacer())
                .child(customize_btn),
        )
        .child(
            text("These are the default shortcuts. You can change or disable any of them in Settings → Shortcuts.")
                .font(p.description())
                .color(p.muted())
                .wrap()
                .w_full(),
        )
        .child(chips);
    #[cfg(windows)]
    let card = card.child(
        text("Tip: If PoE 2 runs as Administrator, run bargain_poe2 as Administrator too.")
            .font(p.meta())
            .color(p.tone(Tone::Warning))
            .wrap()
            .w_full(),
    );
    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn modal_footer(state: &AppState, p: Paint) -> El {
    let done_btn = Button::new("Got it, close guide")
        .key("onboarding-got-it")
        .help("Dismiss setup guide (re-open anytime from Settings)")
        .tone(if state.has_poesessid {
            ButtonTone::Primary
        } else {
            ButtonTone::Neutral
        })
        .on_press(|s: &mut AppState| s.set_setup_dismissed(true))
        .build(p);

    row()
        .key("onboarding-foot")
        .w_full()
        .px(16.0)
        .py(9.0)
        .gap(12.0)
        .center_y()
        .child(
            el().grow(1.0).min_w(0.0).child(
                text("Re-open anytime via Setup Guide in Settings.")
                    .font(p.meta())
                    .color(p.faint())
                    .wrap()
                    .w_full(),
            ),
        )
        .child(done_btn)
}

/// Renders the local Chrome Native Messaging sync setup card under Settings → Account.
#[must_use]
pub fn chrome_sync_section(state: &AppState, p: Paint) -> El {
    let mut ext_controls = row()
        .gap(6.0)
        .center_y()
        .child(
            Button::new("Download (.zip)")
                .key("chrome-download-zip")
                .help("Download the Chrome Sync extension zip from GitHub Releases")
                .tone(ButtonTone::Primary)
                .size(ButtonSize::Small)
                .on_press_tx(|_: &mut AppState, tx| {
                    crate::theme::safe_open_url(tx, CHROME_EXT_ZIP_URL);
                })
                .build(p),
        )
        .child(
            Button::new("Guide")
                .key("chrome-open-guide")
                .help("Open Chrome Sync extension setup guide on GitHub")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press_tx(|_: &mut AppState, tx| {
                    crate::theme::safe_open_url(tx, CHROME_EXT_GUIDE_URL);
                })
                .build(p),
        );
    if state.chrome_extension_dir.is_some() {
        ext_controls = ext_controls.child(
            Button::new("Open Folder")
                .key("chrome-open-folder")
                .help("Open local Chrome Sync extension folder")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(AppState::open_chrome_extension_folder)
                .build(p),
        );
    }

    let host_controls = row()
        .gap(6.0)
        .center_y()
        .child(
            Button::new("Register Chrome Host")
                .key("register-chrome-host")
                .help("Register the local Native Messaging host manifest for Chrome/Chromium")
                .tone(ButtonTone::Neutral)
                .size(ButtonSize::Small)
                .on_press(AppState::install_chrome_host)
                .build(p),
        )
        .child(
            Button::new("Open Trade Site")
                .key("chrome-open-trade")
                .help("Open pathofexile.com/trade2 in your browser")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press_tx(|_: &mut AppState, tx| crate::theme::safe_open_url(tx, TRADE2_URL))
                .build(p),
        );

    let mut section = crate::themes::ThemedSection::new("chrome-sync", "Chrome Extension Sync")
        .icon(&crate::icons::PUZZLE)
        .caption("Automatic local cookie sync (no external servers)")
        .row(
            SettingsRow::new("chrome-extension-row", "Install Chrome Sync Extension")
                .description(
                    "Download & unzip chrome-sync, then chrome://extensions → Developer mode → Load unpacked.",
                )
                .control(ext_controls)
                .build(p),
        )
        .row(
            SettingsRow::new("chrome-host-row", "Native Messaging Host")
                .description(
                    "Auto-registered on startup (HKCU on Windows / ~/.config on Linux). Click to refresh.",
                )
                .control(host_controls)
                .build(p),
        );
    if let Some((msg, is_error)) = &state.chrome_host_status {
        let callout = if *is_error {
            Callout::danger("chrome-host-status", "Chrome host error")
        } else {
            Callout::success("chrome-host-status", "Chrome host ready")
        }
        .role("status")
        .description(msg.clone())
        .build(p);
        section = section.below(callout);
    }
    section.build(p)
}
