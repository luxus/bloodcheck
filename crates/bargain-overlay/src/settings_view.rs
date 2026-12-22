//! Settings window UI built on `anomaly-rune-ui` (`DensityProfile::Utility`).

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, DensityProfile, Paint, Picker, PickerStyle, Reserved,
    Segmented, SettingsRow, ShortcutRecorder, page, surface,
};
use bargain_parser::whisper_reply_templates;
use rune::{Cx, El, el, row, secret_input, text, text_input};

use crate::icons;
use crate::macros::SettingsTab;
use crate::settings_tabs::{chat_commands_tab, regex_hotkeys_tab};
use crate::state::{
    AppState, auto_search_from_preset, auto_search_preset_index, hotkey_backend_from_index,
    hotkey_backend_index, listing_status_from_index, listing_status_index,
    preselect_mode_from_index, preselect_mode_index, primary_currency_from_index,
    primary_currency_index, stat_fill_mode_from_index, stat_fill_mode_index,
};
use crate::theme::clip_line;

#[cfg(target_os = "linux")]
const HYPRLAND_BIND_SNIPPET: &str = "bind = CTRL, D, exec, bargain_poe2 trigger price-check";

/// Top-level Rune view builder for the `bargain_poe2` Settings window.
#[must_use]
pub fn settings_view(state: &AppState, cx: &mut Cx<AppState>) -> El {
    let p = crate::themes::theme_paint(cx, &state.theme, state.dark, DensityProfile::Utility);
    let mut layer = Vec::new();

    let body = match state.active_tab {
        SettingsTab::General => {
            let mut sections = vec![
                league_section(state, p, &mut layer),
                integration_section(state, p),
                updates_section(state, p),
            ];
            if state.current_zone.is_some() || !state.recent_whispers.is_empty() {
                sections.push(activity_section(state, p));
            }
            sections.push(application_section(state, p));
            page(p, "general-page", sections)
        }
        SettingsTab::Shortcuts => page(p, "shortcuts-page", [shortcuts_section(state, p)]),
        SettingsTab::ChatCommands => chat_commands_tab(state, p),
        SettingsTab::RegexHotkeys => regex_hotkeys_tab(state, p),
        SettingsTab::Account => page(
            p,
            "account-page",
            [
                credentials_section(state, p),
                crate::onboarding_view::chrome_sync_section(state, p),
            ],
        ),
    };

    let shell = crate::settings_shell::render_settings_shell(state, body, p);

    crate::theme_selector::mount_theme_selector_modal(state, p, &mut layer);
    crate::onboarding_view::mount_onboarding_modal(state, p, &mut layer);
    anomaly_rune_ui::ToastOverlay::new(&state.toasts, |s: &mut AppState| &mut s.toasts)
        .inset(16.0, 16.0)
        .mount(p, cx, &mut layer);

    el().key("settings-root")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(shell)
        .children(layer)
}

fn update_status_summary(status: &crate::updater_worker::UpdateStatus) -> (String, bool) {
    use crate::updater_worker::UpdateStatus;
    match status {
        UpdateStatus::Idle => (
            format!("Current version: v{}", env!("CARGO_PKG_VERSION")),
            false,
        ),
        UpdateStatus::Checking => ("Checking GitHub Releases…".to_owned(), true),
        UpdateStatus::UpToDate => (
            format!("Up to date (v{}).", env!("CARGO_PKG_VERSION")),
            false,
        ),
        UpdateStatus::Available {
            tag, channel_hint, ..
        } => {
            let mut msg = format!("Update {tag} is available.");
            if let Some(hint) = channel_hint {
                msg.push(' ');
                msg.push_str(hint);
            }
            (msg, false)
        }
        UpdateStatus::Downloading => ("Downloading and verifying SHA-256…".to_owned(), true),
        UpdateStatus::ReadyToRestart { tag } => (
            format!("Update {tag} installed — restart to finish."),
            false,
        ),
        UpdateStatus::Failed(err) => (
            format!("Update check failed: {}", clip_line(err, 72)),
            false,
        ),
    }
}

fn updates_section(state: &AppState, p: Paint) -> El {
    use crate::updater_worker::UpdateStatus;

    let (status_desc, checking_or_busy) = update_status_summary(&state.update_status);

    let mut actions = row().gap(6.0).center_y();
    match &state.update_status {
        UpdateStatus::Available {
            notes_url,
            can_self_update,
            ..
        } => {
            if *can_self_update {
                actions = actions.child(
                    Button::new("Download & Update")
                        .key("update-apply")
                        .help("Download, verify SHA-256, and install the update")
                        .tone(ButtonTone::Primary)
                        .size(ButtonSize::Small)
                        .on_press(AppState::apply_available_update)
                        .build(p),
                );
            }
            let url = notes_url.clone();
            actions = actions.child(
                Button::new("Release notes")
                    .key("update-notes")
                    .help("Open release notes on GitHub")
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Small)
                    .on_press_tx(move |_: &mut AppState, tx| crate::theme::safe_open_url(tx, &url))
                    .build(p),
            );
        }
        UpdateStatus::ReadyToRestart { .. } => {
            actions = actions.child(
                Button::new("Restart now")
                    .key("update-restart")
                    .help("Restart bargain_poe2 to apply the downloaded update")
                    .tone(ButtonTone::Primary)
                    .size(ButtonSize::Small)
                    .on_press(AppState::restart_after_update)
                    .build(p),
            );
        }
        _ => {}
    }

    actions = actions.child(
        Button::new(if checking_or_busy {
            "Checking…"
        } else {
            "Check now"
        })
        .key("update-check-now")
        .help("Check GitHub Releases for a newer version")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .disabled(checking_or_busy)
        .on_press(AppState::check_for_updates)
        .build(p),
    );

    crate::themes::ThemedSection::new("updates", "Updates")
        .icon(&icons::DOWNLOAD)
        .row(
            SettingsRow::new("update-status", format!("v{}", env!("CARGO_PKG_VERSION")))
                .description(status_desc)
                .control(actions)
                .build(p),
        )
        .row(
            SettingsRow::new("update-auto-check", "Auto-check on startup")
                .description("Checks GitHub Releases in the background when bargain_poe2 starts.")
                .switch(state.auto_check_updates, AppState::apply_auto_check_updates)
                .build(p),
        )
        .build(p)
}

fn league_section(state: &AppState, p: Paint, layer: &mut Vec<El>) -> El {
    let load_label = if state.leagues_loading {
        "Loading…"
    } else if state.available_leagues.is_empty() {
        "Load Leagues"
    } else {
        "Reload"
    };
    let load_btn = Button::new(load_label)
        .key("load-leagues")
        .help("Fetch active PoE 2 leagues from trade2")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .disabled(state.leagues_loading)
        .on_press(AppState::request_fetch_leagues)
        .build(p);

    let league_control = if state.available_leagues.is_empty() {
        surface::control_field(
            el().w(196.0).px(8.0).py(5.0).child(
                text_input(&state.league, p.row_title())
                    .key("settings-league")
                    .label("Active league")
                    .single_line()
                    .placeholder("Standard", p.faint())
                    .color(p.text())
                    .on_edit(|s: &mut AppState| &mut s.league)
                    .on_submit(|s: &mut AppState, _| s.commit_league_input())
                    .on_focus_lost(|s: &mut AppState, _| s.commit_league_input()),
            ),
            p,
            p.m.radii.md,
            false,
        )
    } else {
        let options = state.league_picker_options();
        let current = {
            let trimmed = state.league.text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        };
        Picker::new(
            "league-picker",
            &options,
            current,
            &state.league_picker,
            |s: &mut AppState| &mut s.league_picker,
        )
        .style(PickerStyle::Field)
        .width(196.0)
        .label("Active league")
        .on_choose(|s: &mut AppState, id, _| s.select_league(id))
        .build(p, layer)
    };

    let inline = row()
        .gap(6.0)
        .center_y()
        .child(league_control)
        .child(load_btn);

    let reload_econ_btn = Button::new(if state.economy_loading {
        "Reloading…"
    } else {
        "Force Reload"
    })
    .key("economy-force-reload")
    .help("Force refresh cached prices from poe.ninja and poe2scout")
    .tone(ButtonTone::Neutral)
    .size(ButtonSize::Small)
    .disabled(state.economy_loading)
    .on_press(AppState::force_reload_economy)
    .build(p);

    crate::themes::ThemedSection::new("league", "Trade League")
        .icon(&icons::GLOBE)
        .row(
            SettingsRow::new("league-active", "Active league")
                .description("Used for trade2 queries and browser links.")
                .control(inline)
                .build(p),
        )
        .row(
            SettingsRow::new("economy-cache", "Economy cache")
                .description(state.economy_status.clone())
                .control(reload_econ_btn)
                .build(p),
        )
        .build(p)
}

const MASKED_DISPLAY: &str = "••••••••••••";

impl AppState {
    fn begin_edit_poesessid(&mut self) {
        self.editing_poesessid = true;
    }

    fn finish_edit_poesessid(&mut self) {
        self.editing_poesessid = false;
        self.commit_credentials();
    }

    fn begin_edit_cf_clearance(&mut self) {
        self.cf_clearance_draft = rune::SecretInput::empty();
        self.editing_cf_clearance = true;
    }

    fn commit_cf_clearance_draft(&mut self) {
        let next = self.cf_clearance_draft.expose_secret(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        });
        self.cf_clearance_draft = rune::SecretInput::empty();
        self.editing_cf_clearance = false;
        if let Some(value) = next {
            self.cf_clearance.replace_str(&value);
            self.commit_credentials();
        }
    }

    fn cancel_edit_cf_clearance(&mut self) {
        self.cf_clearance_draft = rune::SecretInput::empty();
        self.editing_cf_clearance = false;
    }

    fn clear_cf_clearance(&mut self) {
        self.cf_clearance.replace_str("");
        self.cf_clearance_draft = rune::SecretInput::empty();
        self.editing_cf_clearance = false;
        self.commit_credentials();
    }
}

fn secret_display_summary(secret: &rune::SecretInput) -> (bool, String) {
    let revealed = secret.is_revealed();
    secret.expose_secret(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return (false, String::new());
        }
        if !revealed {
            return (true, MASKED_DISPLAY.to_owned());
        }
        let count = trimmed.chars().count();
        if count <= 34 {
            (true, trimmed.to_owned())
        } else {
            let head: String = trimmed.chars().take(10).collect();
            let tail: String = trimmed
                .chars()
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            (true, format!("{head}…{tail} ({count})"))
        }
    })
}

fn poesessid_control(state: &AppState, p: Paint) -> El {
    let (has_value, summary) = secret_display_summary(&state.poesessid);
    let revealed = state.poesessid.is_revealed();
    let toggle = Button::new(if revealed { "Hide" } else { "Show" })
        .key("settings-poesessid-toggle")
        .help(if revealed {
            "Mask secret value"
        } else {
            "Reveal secret value"
        })
        .tone(ButtonTone::Ghost)
        .size(ButtonSize::Small)
        .on_press(AppState::toggle_poesessid_visibility)
        .build(p);

    if !has_value || state.editing_poesessid {
        let field = surface::control_field(
            el().w(200.0).px(8.0).py(5.0).child(
                secret_input(&state.poesessid, p.row_title())
                    .key("settings-poesessid")
                    .label("POESESSID cookie")
                    .placeholder("paste POESESSID", p.faint())
                    .color(p.text())
                    .on_secret_edit(|s: &mut AppState| &mut s.poesessid)
                    .on_submit(|s: &mut AppState, _| s.finish_edit_poesessid())
                    .on_focus_lost(|s: &mut AppState, _| s.finish_edit_poesessid()),
            ),
            p,
            p.m.radii.md,
            false,
        );
        let mut r = row().gap(6.0).center_y().child(field);
        if state.editing_poesessid {
            r = r.child(
                Button::new("Done")
                    .key("settings-poesessid-done")
                    .help("Save and close editor")
                    .tone(ButtonTone::Neutral)
                    .size(ButtonSize::Small)
                    .on_press(AppState::finish_edit_poesessid)
                    .build(p),
            );
        }
        return r.child(toggle);
    }

    let field = surface::control_field(
        el().w(200.0).px(8.0).py(5.0).child(
            text(summary)
                .font(p.tabular(p.description()))
                .color(p.text())
                .truncate(),
        ),
        p,
        p.m.radii.md,
        false,
    );
    let edit_btn = Button::new("Edit")
        .key("settings-poesessid-edit")
        .help("Edit POESESSID cookie")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .on_press(AppState::begin_edit_poesessid)
        .build(p);
    row()
        .gap(6.0)
        .center_y()
        .child(field)
        .child(edit_btn)
        .child(toggle)
}

fn cf_clearance_control(state: &AppState, p: Paint) -> El {
    let (has_value, summary) = secret_display_summary(&state.cf_clearance);
    if !has_value || state.editing_cf_clearance {
        let field = surface::control_field(
            el().w(200.0).px(8.0).py(5.0).child(
                secret_input(&state.cf_clearance_draft, p.row_title())
                    .key("settings-cf-clearance")
                    .label("cf_clearance cookie")
                    .placeholder("paste new cf_clearance", p.faint())
                    .color(p.text())
                    .on_secret_edit(|s: &mut AppState| &mut s.cf_clearance_draft)
                    .on_submit(|s: &mut AppState, _| s.commit_cf_clearance_draft())
                    .on_focus_lost(|s: &mut AppState, _| s.commit_cf_clearance_draft()),
            ),
            p,
            p.m.radii.md,
            false,
        );
        let mut r = row().gap(6.0).center_y().child(field);
        if has_value {
            r = r
                .child(
                    Button::new("Cancel")
                        .key("settings-cf-clearance-cancel")
                        .help("Keep existing cf_clearance cookie")
                        .tone(ButtonTone::Ghost)
                        .size(ButtonSize::Small)
                        .on_press(AppState::cancel_edit_cf_clearance)
                        .build(p),
                )
                .child(
                    Button::new("Clear")
                        .key("settings-cf-clearance-clear")
                        .help("Remove stored cf_clearance cookie")
                        .tone(ButtonTone::Ghost)
                        .size(ButtonSize::Small)
                        .on_press(AppState::clear_cf_clearance)
                        .build(p),
                );
        }
        return r;
    }

    let revealed = state.cf_clearance.is_revealed();
    let field = surface::control_field(
        el().w(200.0).px(8.0).py(5.0).child(
            text(summary)
                .font(p.tabular(p.description()))
                .color(p.text())
                .truncate(),
        ),
        p,
        p.m.radii.md,
        false,
    );
    let replace_btn = Button::new("Replace")
        .key("settings-cf-clearance-edit")
        .help("Paste a new cf_clearance cookie")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .on_press(AppState::begin_edit_cf_clearance)
        .build(p);
    let toggle = Button::new(if revealed { "Hide" } else { "Show" })
        .key("settings-cf-clearance-toggle")
        .help(if revealed {
            "Mask secret value"
        } else {
            "Show abbreviated cf_clearance preview"
        })
        .tone(ButtonTone::Ghost)
        .size(ButtonSize::Small)
        .on_press(AppState::toggle_cf_clearance_visibility)
        .build(p);
    row()
        .gap(6.0)
        .center_y()
        .child(field)
        .child(replace_btn)
        .child(toggle)
}

fn credentials_section(state: &AppState, p: Paint) -> El {
    let ua_field = surface::control_field(
        el().w(240.0).px(8.0).py(5.0).child(
            text_input(&state.user_agent, p.description())
                .key("settings-user-agent")
                .label("User-Agent header")
                .single_line()
                .placeholder("bargain_poe2/0.1", p.faint())
                .color(p.text())
                .on_edit(|s: &mut AppState| &mut s.user_agent)
                .on_submit(|s: &mut AppState, _| s.commit_credentials())
                .on_focus_lost(|s: &mut AppState, _| s.commit_credentials()),
        ),
        p,
        p.m.radii.md,
        false,
    );

    let paste_curl_btn = Button::new("Paste cURL")
        .key("paste-curl-btn")
        .help("Import POESESSID / cf_clearance cookies from clipboard cURL")
        .tone(ButtonTone::Primary)
        .size(ButtonSize::Small)
        .on_press(AppState::import_curl_from_clipboard)
        .build(p);

    let below = if let Some((msg, is_error)) = &state.curl_status {
        if *is_error {
            Callout::danger("curl-status", "Paste cURL failed")
        } else {
            Callout::success("curl-status", "Paste cURL")
        }
        .role("status")
        .description(msg.clone())
        .build(p)
    } else {
        text("Sign in on pathofexile.com/trade2 → F12 → Network → Copy as cURL → Paste cURL. Saved mode 0600.")
            .font(p.description())
            .color(p.muted())
            .wrap()
            .w_full()
    };

    crate::themes::ThemedSection::new("session", "Session & Cloudflare")
        .icon(&icons::KEY)
        .accessory(paste_curl_btn)
        .row(
            SettingsRow::new("poesessid", "POESESSID")
                .description("Signed-in session cookie (required for Hideout travel; guest cookies are rejected).")
                .control(poesessid_control(state, p))
                .build(p),
        )
        .row(
            SettingsRow::new("cf-clearance", "cf_clearance")
                .description("Optional cookie after solving Cloudflare in browser.")
                .control(cf_clearance_control(state, p))
                .build(p),
        )
        .row(
            SettingsRow::new("user-agent", "User-Agent")
                .description("HTTP User-Agent sent to pathofexile.com.")
                .control(ua_field)
                .build(p),
        )
        .below(below)
        .build(p)
}

fn shortcuts_section(state: &AppState, p: Paint) -> El {
    let backend_segmented = Segmented::new(
        "hotkey-backend",
        &["Auto", "Portal", "Manual"],
        Some(hotkey_backend_index(&state.hotkey_backend)),
    )
    .label("Shortcut backend")
    .on_pick(|s: &mut AppState, idx, _| {
        s.set_hotkey_backend(hotkey_backend_from_index(idx));
    })
    .build(p);

    let section = crate::themes::ThemedSection::new("shortcuts", "Shortcuts")
        .icon(&icons::KEYBOARD)
        .caption("Click chord to record · Esc cancels")
        .row(
            SettingsRow::new("hotkey-backend-row", "Shortcut backend")
                .description(state.active_hotkey_backend_label.clone())
                .control(backend_segmented)
                .build(p),
        )
        .row(hotkey_hold_row(state, p))
        .row(hotkey_locked_row(state, p))
        .row(hotkey_item_search_row(state, p))
        .row(hotkey_settings_row(state, p));
    #[cfg(target_os = "linux")]
    let section = section.row(
        SettingsRow::new("hyprland-bind", "Manual CLI bind")
            .description(HYPRLAND_BIND_SNIPPET)
            .control(
                Button::new("Copy")
                    .key("copy-hyprland-bind")
                    .help("Copy Hyprland bind snippet to clipboard")
                    .tone(ButtonTone::Ghost)
                    .size(ButtonSize::Small)
                    .on_press(|s: &mut AppState| {
                        s.copy_text(
                            HYPRLAND_BIND_SNIPPET.to_owned(),
                            "Copied Hyprland bind snippet to clipboard.",
                        );
                    })
                    .build(p),
            )
            .build(p),
    );
    section.build(p)
}

fn hotkey_hold_row(state: &AppState, p: Paint) -> El {
    let rec = ShortcutRecorder::new("rec-hold", &state.hotkey_hold, |s: &mut AppState| {
        &mut s.hotkey_hold
    })
    .inline()
    .label("Price Check (Hold to peek)")
    .reserved(
        Reserved::new()
            .with_state(&state.hotkey_locked, "Price Check (Keep Open)")
            .with_state(&state.hotkey_item_search, "Economy Search")
            .with_state(&state.hotkey_settings, "Open Settings"),
    )
    .reset_to_spec("ctrl+d")
    .clearable(true)
    .on_change(|s: &mut AppState, next, _| s.apply_hotkey_hold(next))
    .build(p);

    SettingsRow::new("hotkey-hold-row", "Price Check (Hold)")
        .description_or_problem(
            &state.hotkey_hold,
            "Hold to peek prices; release hides unless clicked.",
        )
        .control(rec)
        .build(p)
}

fn hotkey_locked_row(state: &AppState, p: Paint) -> El {
    let rec = ShortcutRecorder::new("rec-locked", &state.hotkey_locked, |s: &mut AppState| {
        &mut s.hotkey_locked
    })
    .inline()
    .label("Price Check (Keep Open)")
    .reserved(
        Reserved::new()
            .with_state(&state.hotkey_hold, "Price Check (Hold)")
            .with_state(&state.hotkey_item_search, "Economy Search")
            .with_state(&state.hotkey_settings, "Open Settings"),
    )
    .reset_to_spec("ctrl+alt+d")
    .clearable(true)
    .on_change(|s: &mut AppState, next, _| s.apply_hotkey_locked(next))
    .build(p);

    SettingsRow::new("hotkey-locked-row", "Price Check (Keep Open)")
        .description_or_problem(
            &state.hotkey_locked,
            "Opens the popup and keeps it open until dismissed.",
        )
        .control(rec)
        .build(p)
}

fn hotkey_settings_row(state: &AppState, p: Paint) -> El {
    let rec = ShortcutRecorder::new(
        "rec-settings",
        &state.hotkey_settings,
        |s: &mut AppState| &mut s.hotkey_settings,
    )
    .inline()
    .label("Open Settings")
    .reserved(
        Reserved::new()
            .with_state(&state.hotkey_hold, "Price Check (Hold)")
            .with_state(&state.hotkey_locked, "Price Check (Keep Open)")
            .with_state(&state.hotkey_item_search, "Economy Search"),
    )
    .reset_to_spec("ctrl+alt+s")
    .clearable(true)
    .on_change(|s: &mut AppState, next, _| s.apply_hotkey_settings(next))
    .build(p);

    SettingsRow::new("hotkey-settings-row", "Open Settings")
        .description_or_problem(
            &state.hotkey_settings,
            "Opens this Settings window from anywhere.",
        )
        .control(rec)
        .build(p)
}

fn hotkey_item_search_row(state: &AppState, p: Paint) -> El {
    let rec = ShortcutRecorder::new(
        "rec-item-search",
        &state.hotkey_item_search,
        |s: &mut AppState| &mut s.hotkey_item_search,
    )
    .inline()
    .label("Economy Search")
    .reserved(
        Reserved::new()
            .with_state(&state.hotkey_hold, "Price Check (Hold)")
            .with_state(&state.hotkey_locked, "Price Check (Keep Open)")
            .with_state(&state.hotkey_settings, "Open Settings"),
    )
    .reset_to_spec("ctrl+space")
    .clearable(true)
    .on_change(|s: &mut AppState, next, _| s.apply_hotkey_item_search(next))
    .build(p);

    SettingsRow::new("hotkey-item-search-row", "Economy Search")
        .description_or_problem(
            &state.hotkey_item_search,
            "Opens quick economy search for currencies, uniques, and fragments.",
        )
        .control(rec)
        .build(p)
}

fn integration_section(state: &AppState, p: Paint) -> El {
    let auto_search_segmented = Segmented::new(
        "auto-search-mode",
        &["Instant", "0.5s", "1.0s", "Manual"],
        Some(auto_search_preset_index(
            &state.auto_search_mode,
            state.auto_search_delay_ms,
        )),
    )
    .label("Auto search mode")
    .on_pick(|s: &mut AppState, idx, _| {
        let (mode, delay_ms) = auto_search_from_preset(idx);
        s.apply_auto_search(mode, delay_ms);
    })
    .build(p);

    let fill_ctrl = stat_fill_control(state, p);

    let preselect_segmented = Segmented::new(
        "preselect-mode",
        &["Smart", "All", "None"],
        Some(preselect_mode_index(&state.preselect_mode)),
    )
    .label("Mod pre-selection mode")
    .on_pick(|s: &mut AppState, idx, _| {
        s.apply_preselect_mode(preselect_mode_from_index(idx));
    })
    .build(p);

    let currency_segmented = Segmented::new(
        "primary-currency",
        &["Exalted Orb", "Chaos Orb"],
        Some(primary_currency_index(&state.primary_currency)),
    )
    .label("Primary base currency")
    .on_pick(|s: &mut AppState, idx, _| {
        s.apply_primary_currency(primary_currency_from_index(idx));
    })
    .build(p);

    let client_ctrl = client_txt_control(state, p);

    let status_segmented = Segmented::new(
        "listing-status",
        &["Instant", "All Online", "Online", "Any"],
        Some(listing_status_index(&state.listing_status)),
    )
    .label("Listing status")
    .on_pick(|s: &mut AppState, idx, _| {
        s.apply_listing_status(listing_status_from_index(idx));
    })
    .build(p);

    crate::themes::ThemedSection::new("integration", "Price Check & Appearance")
        .icon(&icons::SLIDERS)
        .row(
            SettingsRow::new("listing-status", "Listing status")
                .description("Instant targets PoE 2 asynchronous buyout listings (securable).")
                .control(status_segmented)
                .build(p),
        )
        .row(
            SettingsRow::new("auto-search", "Auto search")
                .description("Delay lets you adjust filters or cancel before querying trade2.")
                .control(auto_search_segmented)
                .build(p),
        )
        .row(
            SettingsRow::new("stat-fill", "Fill stat values")
                .description("Pre-fills modifier minimums with ±% tolerance or exact value.")
                .control(fill_ctrl)
                .build(p),
        )
        .row(
            SettingsRow::new("preselect-mode", "Mod pre-selection")
                .description("Smart weights core mods, adds Pseudo Ele Res, skips runes & junk.")
                .control(preselect_segmented)
                .build(p),
        )
        .row(always_select_mods_row(state, p))
        .row(always_ignore_mods_row(state, p))
        .row(header_links_row(state, p))
        .row(
            SettingsRow::new("primary-currency", "Primary base currency")
                .description("Preferred currency for price summary when enough listings match.")
                .control(currency_segmented)
                .build(p),
        )
        .row(
            SettingsRow::new("restore-clip", "Restore clipboard")
                .description("Put your previous clipboard contents back after Ctrl+C.")
                .switch(state.restore_clipboard, |s: &mut AppState, on| {
                    s.apply_restore_clipboard(on);
                })
                .build(p),
        )
        .row(
            SettingsRow::new("client-txt", "Client.txt path")
                .description(
                    "Optional: only needed for zone/whisper log watcher (disabled when empty).",
                )
                .control(client_ctrl)
                .build(p),
        )
        .row(theme_picker_row(state, p))
        .row(dark_mode_row(state, p))
        .build(p)
}

fn always_select_mods_row(state: &AppState, p: Paint) -> El {
    SettingsRow::new("always-select-mods", "Always select mods")
        .description("Comma-separated mod keywords to force on in Smart mode.")
        .control(mod_override_input(
            "settings-always-select",
            "Always select mod keywords",
            "spirit, movement speed",
            &state.always_select_mods,
            |s| &mut s.always_select_mods,
            p,
        ))
        .build(p)
}

fn always_ignore_mods_row(state: &AppState, p: Paint) -> El {
    SettingsRow::new("always-ignore-mods", "Always ignore mods")
        .description("Comma-separated mod keywords to force off in Smart mode.")
        .control(mod_override_input(
            "settings-always-ignore",
            "Always ignore mod keywords",
            "light radius, thorns",
            &state.always_ignore_mods,
            |s| &mut s.always_ignore_mods,
            p,
        ))
        .build(p)
}

fn mod_override_input(
    key: &'static str,
    label: &'static str,
    placeholder: &'static str,
    edit: &rune::TextEdit,
    accessor: fn(&mut AppState) -> &mut rune::TextEdit,
    p: Paint,
) -> El {
    surface::control_field(
        el().w(220.0).px(8.0).py(5.0).child(
            text_input(edit, p.description())
                .key(key)
                .label(label)
                .single_line()
                .placeholder(placeholder, p.faint())
                .color(p.text())
                .on_edit(accessor)
                .on_submit(|s: &mut AppState, _| s.commit_mod_overrides())
                .on_focus_lost(|s: &mut AppState, _| s.commit_mod_overrides()),
        ),
        p,
        p.m.radii.md,
        false,
    )
}

fn header_links_row(state: &AppState, p: Paint) -> El {
    let wiki_btn = Button::new(if state.show_wiki_link {
        "✓ Wiki"
    } else {
        "Wiki"
    })
    .key("toggle-header-wiki")
    .help("Show or hide poe2wiki.net link button in the popup header")
    .tone(if state.show_wiki_link {
        ButtonTone::Primary
    } else {
        ButtonTone::Neutral
    })
    .size(ButtonSize::Small)
    .on_press(|s: &mut AppState| s.apply_show_wiki_link(!s.show_wiki_link))
    .build(p);

    let db_btn = Button::new(if state.show_poe2db_link {
        "✓ poe2db"
    } else {
        "poe2db"
    })
    .key("toggle-header-poe2db")
    .help("Show or hide poe2db.tw link button in the popup header")
    .tone(if state.show_poe2db_link {
        ButtonTone::Primary
    } else {
        ButtonTone::Neutral
    })
    .size(ButtonSize::Small)
    .on_press(|s: &mut AppState| s.apply_show_poe2db_link(!s.show_poe2db_link))
    .build(p);

    let coe_btn = Button::new(if state.show_coe_link {
        "✓ CoE"
    } else {
        "CoE"
    })
    .key("toggle-header-coe")
    .help("Show or hide Craft of Exile link button in the popup header")
    .tone(if state.show_coe_link {
        ButtonTone::Primary
    } else {
        ButtonTone::Neutral
    })
    .size(ButtonSize::Small)
    .on_press(|s: &mut AppState| s.apply_show_coe_link(!s.show_coe_link))
    .build(p);

    SettingsRow::new("header-links", "Item header links")
        .description("Show quick external link buttons in the popup header.")
        .control(
            row()
                .gap(6.0)
                .center_y()
                .child(wiki_btn)
                .child(db_btn)
                .child(coe_btn),
        )
        .build(p)
}

fn dark_mode_row(state: &AppState, p: Paint) -> El {
    SettingsRow::new("dark-mode", "Dark appearance")
        .description("Toggle between dark and light surface tones.")
        .switch(state.dark, AppState::apply_dark_mode)
        .build(p)
}

fn theme_picker_row(state: &AppState, p: Paint) -> El {
    let trigger = crate::theme_selector::theme_selector_trigger(state, p);

    SettingsRow::new("color-theme", "Color theme")
        .description(format!(
            "{} — click to filter or press ↑/↓ to preview live.",
            crate::themes::theme_display_name(&state.theme)
        ))
        .control(trigger)
        .build(p)
}

fn client_txt_control(state: &AppState, p: Paint) -> El {
    #[cfg(windows)]
    let placeholder = r"C:\Program Files (x86)\...\Client.txt";
    #[cfg(not(windows))]
    let placeholder = "/home/player/.../Client.txt";
    let client_input = surface::control_field(
        el().w(200.0).px(8.0).py(5.0).child(
            text_input(&state.client_txt_path, p.description())
                .key("settings-client-txt")
                .label("Client.txt path")
                .single_line()
                .placeholder(placeholder, p.faint())
                .color(p.text())
                .on_edit(|s: &mut AppState| &mut s.client_txt_path)
                .on_submit(|s: &mut AppState, _| s.commit_client_txt())
                .on_focus_lost(|s: &mut AppState, _| s.commit_client_txt()),
        ),
        p,
        p.m.radii.md,
        false,
    );
    let mut ctrl = row().gap(6.0).center_y().child(client_input);
    if state.detected_client_txt.is_some() {
        ctrl = ctrl.child(
            Button::new("Detect")
                .key("use-detected-client-txt")
                .help("Fill in the auto-detected Path of Exile 2 Client.txt path")
                .tone(ButtonTone::Ghost)
                .size(ButtonSize::Small)
                .on_press(AppState::use_detected_client_txt)
                .build(p),
        );
    }
    ctrl
}

fn stat_fill_control(state: &AppState, p: Paint) -> El {
    let fill_mode_segmented = Segmented::new(
        "stat-fill-mode",
        &["± %", "Exact"],
        Some(stat_fill_mode_index(&state.stat_fill_mode)),
    )
    .label("Fill stat values mode")
    .on_pick(|s: &mut AppState, idx, _| {
        s.apply_stat_fill_mode(stat_fill_mode_from_index(idx));
    })
    .build(p);

    let mut fill_ctrl = row().gap(6.0).center_y();
    if state.stat_fill_mode != "exact" {
        let pct_field = surface::control_field(
            el().w(48.0).px(6.0).py(4.0).child(
                text_input(&state.stat_fill_percent, p.tabular(p.row_title()))
                    .key("settings-stat-fill-pct")
                    .label("Stat fill tolerance percent")
                    .single_line()
                    .color(p.text())
                    .on_edit(|s: &mut AppState| &mut s.stat_fill_percent)
                    .on_submit(|s: &mut AppState, _| s.commit_stat_fill_percent())
                    .on_focus_lost(|s: &mut AppState, _| s.commit_stat_fill_percent()),
            ),
            p,
            p.m.radii.md,
            false,
        );
        fill_ctrl = fill_ctrl
            .child(pct_field)
            .child(text("%").font(p.description()).color(p.muted()));
    }
    fill_ctrl.child(fill_mode_segmented)
}

fn activity_section(state: &AppState, p: Paint) -> El {
    let zone_copy = state
        .current_zone
        .as_deref()
        .unwrap_or("Waiting for Client.txt events…");

    let mut section = crate::themes::ThemedSection::new("activity", "Activity & Whispers")
        .icon(&icons::MESSAGE)
        .row(
            SettingsRow::new("current-zone", "Current zone")
                .description(zone_copy)
                .build(p),
        );

    if state.recent_whispers.is_empty() {
        section = section.row(
            SettingsRow::new("no-whispers", "Recent whispers")
                .description(
                    "Incoming @From trade messages appear here with one-click copy replies.",
                )
                .build(p),
        );
    } else {
        for (w_idx, whisper) in state.recent_whispers.iter().take(3).enumerate() {
            let mut actions = row().gap(4.0).center_y();
            for (t_idx, (label, text_to_copy)) in whisper_reply_templates(&whisper.sender)
                .into_iter()
                .enumerate()
            {
                actions = actions.child(
                    Button::new(label)
                        .key(format!("settings-whisper-{w_idx}-tpl-{t_idx}"))
                        .help(format!("Copy to clipboard: {text_to_copy}"))
                        .tone(ButtonTone::Neutral)
                        .size(ButtonSize::Small)
                        .on_press(move |s: &mut AppState| {
                            s.copy_text(
                                text_to_copy.clone(),
                                "Copied reply template to clipboard.",
                            );
                        })
                        .build(p),
                );
            }
            section = section.row(
                SettingsRow::new(format!("whisper-{w_idx}"), clip_line(&whisper.sender, 26))
                    .description(clip_line(&whisper.message, 60))
                    .control(actions)
                    .build(p),
            );
        }
    }

    section.build(p)
}

fn application_section(_state: &AppState, p: Paint) -> El {
    let guide_btn = Button::new("Open Guide")
        .key("settings-show-guide")
        .help("Re-open the quick setup guide")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .on_press(|s: &mut AppState| {
            s.set_setup_dismissed(false);
            s.set_active_tab(SettingsTab::General);
        })
        .build(p);

    let quit_btn = Button::new("Close completely")
        .key("settings-quit")
        .help("Exit bargain_poe2 completely, stopping tray icon and global hotkeys")
        .tone(ButtonTone::Danger)
        .size(ButtonSize::Small)
        .on_press(|s: &mut AppState| s.quit_daemon())
        .build(p);

    crate::themes::ThemedSection::new("application", "Application")
        .icon(&icons::POWER)
        .caption("All settings save automatically")
        .row(
            SettingsRow::new("app-setup-guide", "Setup Guide")
                .icon(&icons::BOOK)
                .description("Quick guide for PoE 2 session, league, and shortcuts.")
                .control(guide_btn)
                .build(p),
        )
        .row(
            SettingsRow::new("app-quit", "Close completely")
                .icon(&icons::POWER)
                .description("Quit bargain_poe2 completely (tray icon and hotkeys stop).")
                .control(quit_btn)
                .build(p),
        )
        .build(p)
}
