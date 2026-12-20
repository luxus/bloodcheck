//! Settings window UI hosted as the app's main window (`AppHandle::open()`).

use rune::{Cx, El, ScrollSpec, col, el, row, secret_input, spacer, text, text_input};

use crate::state::AppState;
use crate::theme::{
    BANNER_ERR_BG, BANNER_OK_BG, BG_INPUT, BG_PANEL, BG_WINDOW, BORDER_GOLD, BORDER_SUBTLE, BTN_BG,
    BTN_HOVER, BTN_PRIMARY_BG, BTN_PRIMARY_HOVER, FONT_BADGE, FONT_BODY, FONT_BUTTON, FONT_DETAIL,
    FONT_SECTION, FONT_TITLE, PILL_ACTIVE_BG, PILL_OFF_BG, TEXT_AMBER, TEXT_DIM, TEXT_ERROR,
    TEXT_MAIN, TEXT_MUTED, TEXT_OK, clip_line,
};

/// Top-level Rune view builder for the `bargain_poe2` Settings window.
#[must_use]
pub fn settings_view(state: &AppState, _: &mut Cx<AppState>) -> El {
    let body = col()
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .child(settings_header())
        .child(league_section(state))
        .child(credentials_section(state))
        .child(integration_section(state))
        .child(status_and_footer(state));

    el().w_full()
        .h_full()
        .min_h(0.0)
        .fill(BG_WINDOW)
        .scroll(ScrollSpec::default())
        .child(body)
}

fn settings_header() -> El {
    col()
        .w_full()
        .gap(3.0)
        .child(
            text("bargain_poe2 · Settings")
                .font(FONT_TITLE)
                .color(TEXT_AMBER),
        )
        .child(
            text("Native Path of Exile 2 price checker for Linux / Hyprland")
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
}

fn league_section(state: &AppState) -> El {
    let load_label = if state.leagues_loading {
        "Loading…"
    } else {
        "Load Leagues"
    };

    let mut section = col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(8.0)
        .fill(BG_PANEL)
        .border(1.0, BORDER_SUBTLE)
        .child(text("League").font(FONT_SECTION).color(TEXT_MAIN))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .padding(7.0)
                        .radius(5.0)
                        .fill(BG_INPUT)
                        .border(1.0, BORDER_SUBTLE)
                        .child(
                            text_input(&state.league, FONT_BODY)
                                .key("settings-league")
                                .label("League")
                                .single_line()
                                .placeholder("Standard", TEXT_DIM)
                                .color(TEXT_MAIN)
                                .on_edit(|s: &mut AppState| &mut s.league),
                        ),
                )
                .child(settings_button(load_label, |s: &mut AppState| {
                    s.request_fetch_leagues();
                })),
        );

    if !state.available_leagues.is_empty() {
        let mut pills = row().w_full().gap(6.0);
        for league in state.available_leagues.iter().take(5) {
            let selected = state.league.text.trim() == league.as_str();
            let chosen = league.clone();
            let bg = if selected {
                PILL_ACTIVE_BG
            } else {
                PILL_OFF_BG
            };
            let border = if selected { BORDER_GOLD } else { BORDER_SUBTLE };
            let fg = if selected { TEXT_AMBER } else { TEXT_MUTED };
            pills = pills.child(
                el().padding(5.0)
                    .radius(5.0)
                    .fill(bg)
                    .border(1.0, border)
                    .hit()
                    .on_press(move |s: &mut AppState| s.select_league(&chosen))
                    .child(text(clip_line(league, 18)).font(FONT_BADGE).color(fg)),
            );
        }
        section = section.child(pills);
    }

    section
}

fn secret_field_row(
    key: &'static str,
    label: &'static str,
    placeholder: &'static str,
    secret: &rune::SecretInput,
    on_edit: fn(&mut AppState) -> &mut rune::SecretInput,
    on_toggle: fn(&mut AppState),
) -> El {
    let toggle_label = if secret.is_revealed() { "Hide" } else { "Show" };
    row()
        .w_full()
        .gap(8.0)
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .padding(7.0)
                .radius(5.0)
                .fill(BG_INPUT)
                .border(1.0, BORDER_SUBTLE)
                .child(
                    secret_input(secret, FONT_BODY)
                        .key(key)
                        .label(label)
                        .placeholder(placeholder, TEXT_DIM)
                        .color(TEXT_MAIN)
                        .on_secret_edit(on_edit),
                ),
        )
        .child(settings_button(toggle_label, on_toggle))
}

fn credentials_section(state: &AppState) -> El {
    col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(8.0)
        .fill(BG_PANEL)
        .border(1.0, BORDER_SUBTLE)
        .child(
            text("Session & Cloudflare (stored locally with mode 0600)")
                .font(FONT_SECTION)
                .color(TEXT_MAIN),
        )
        .child(text("POESESSID cookie").font(FONT_DETAIL).color(TEXT_MUTED))
        .child(secret_field_row(
            "settings-poesessid",
            "POESESSID cookie",
            "paste POESESSID from browser",
            &state.poesessid,
            |s| &mut s.poesessid,
            AppState::toggle_poesessid_visibility,
        ))
        .child(
            text("cf_clearance cookie (optional, helps after browser solve)")
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(secret_field_row(
            "settings-cf-clearance",
            "cf_clearance cookie",
            "paste cf_clearance cookie",
            &state.cf_clearance,
            |s| &mut s.cf_clearance,
            AppState::toggle_cf_clearance_visibility,
        ))
        .child(
            text("User-Agent header")
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(
            el().w_full()
                .padding(7.0)
                .radius(5.0)
                .fill(BG_INPUT)
                .border(1.0, BORDER_SUBTLE)
                .child(
                    text_input(&state.user_agent, FONT_DETAIL)
                        .key("settings-user-agent")
                        .label("User-Agent header")
                        .single_line()
                        .placeholder("bargain_poe2/0.1", TEXT_DIM)
                        .color(TEXT_MAIN)
                        .on_edit(|s: &mut AppState| &mut s.user_agent),
                ),
        )
        .child(
            text("Saved to $XDG_STATE_HOME/bargain_poe2/credentials.json (0700 dir, 0600 file).")
                .font(FONT_BADGE)
                .color(TEXT_DIM),
        )
}

fn integration_section(state: &AppState) -> El {
    let mut client_row = row().w_full().gap(8.0).child(
        el().grow(1.0)
            .min_w(0.0)
            .padding(7.0)
            .radius(5.0)
            .fill(BG_INPUT)
            .border(1.0, BORDER_SUBTLE)
            .child(
                text_input(&state.client_txt_path, FONT_DETAIL)
                    .key("settings-client-txt")
                    .label("Client.txt path")
                    .single_line()
                    .placeholder("/home/player/.local/share/Steam/.../Client.txt", TEXT_DIM)
                    .color(TEXT_MAIN)
                    .on_edit(|s: &mut AppState| &mut s.client_txt_path),
            ),
    );
    if state.detected_client_txt.is_some() {
        client_row = client_row.child(settings_button("Use detected", |s: &mut AppState| {
            s.use_detected_client_txt();
        }));
    }

    col()
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(8.0)
        .fill(BG_PANEL)
        .border(1.0, BORDER_SUBTLE)
        .child(
            text("Price Check & Hyprland Integration")
                .font(FONT_SECTION)
                .color(TEXT_MAIN),
        )
        .child(tolerance_and_clipboard_row(state))
        .child(
            text("Path of Exile 2 Client.txt path")
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(client_row)
        .child(
            text("Hyprland bind snippet:")
                .font(FONT_DETAIL)
                .color(TEXT_MUTED),
        )
        .child(
            el().w_full()
                .padding(7.0)
                .radius(5.0)
                .fill(BG_INPUT)
                .border(1.0, BORDER_SUBTLE)
                .child(
                    text("bind = CTRL, D, exec, bargain_poe2 trigger price-check")
                        .font(FONT_DETAIL)
                        .color(TEXT_AMBER),
                ),
        )
}

fn tolerance_and_clipboard_row(state: &AppState) -> El {
    let restore_label = if state.restore_clipboard {
        "✓ Restore clipboard after Ctrl+C"
    } else {
        "  Restore clipboard after Ctrl+C"
    };
    let restore_bg = if state.restore_clipboard {
        PILL_ACTIVE_BG
    } else {
        PILL_OFF_BG
    };

    row()
        .w_full()
        .gap(12.0)
        .child(
            col()
                .gap(4.0)
                .child(
                    text("Default min roll (%)")
                        .font(FONT_DETAIL)
                        .color(TEXT_MUTED),
                )
                .child(
                    el().w(90.0)
                        .padding(6.0)
                        .radius(5.0)
                        .fill(BG_INPUT)
                        .border(1.0, BORDER_SUBTLE)
                        .child(
                            text_input(&state.min_roll_tolerance, FONT_BODY)
                                .key("settings-tolerance")
                                .label("Default minimum roll percentage")
                                .single_line()
                                .color(TEXT_MAIN)
                                .on_edit(|s: &mut AppState| &mut s.min_roll_tolerance),
                        ),
                ),
        )
        .child(
            col()
                .gap(4.0)
                .child(text("Clipboard").font(FONT_DETAIL).color(TEXT_MUTED))
                .child(
                    el().padding(7.0)
                        .radius(5.0)
                        .fill(restore_bg)
                        .border(1.0, BORDER_SUBTLE)
                        .hit()
                        .on_press(|s: &mut AppState| {
                            s.restore_clipboard = !s.restore_clipboard;
                        })
                        .child(text(restore_label).font(FONT_DETAIL).color(TEXT_MAIN)),
                ),
        )
}

fn status_and_footer(state: &AppState) -> El {
    let mut footer = col().w_full().gap(8.0);
    if let Some((msg, is_error)) = &state.status_message {
        let (bg, fg) = if *is_error {
            (BANNER_ERR_BG, TEXT_ERROR)
        } else {
            (BANNER_OK_BG, TEXT_OK)
        };
        footer = footer.child(
            el().key("settings-status")
                .w_full()
                .padding(8.0)
                .radius(6.0)
                .fill(bg)
                .border(1.0, fg)
                .child(text(clip_line(msg, 80)).font(FONT_DETAIL).color(fg)),
        );
    }

    let save_label = if state.saving { "Saving…" } else { "Save" };

    footer.child(
        row()
            .key("settings-actions")
            .w_full()
            .gap(8.0)
            .child(
                el().padding(8.0)
                    .radius(6.0)
                    .fill(BTN_PRIMARY_BG)
                    .hover(BTN_PRIMARY_HOVER)
                    .border(1.0, BORDER_GOLD)
                    .hit()
                    .on_press(|s: &mut AppState| s.submit_save())
                    .child(text(save_label).font(FONT_BUTTON).color(TEXT_MAIN)),
            )
            .child(settings_button("Close", |s: &mut AppState| {
                s.hide_window();
            }))
            .child(spacer())
            .child(settings_button("Quit Daemon", |s: &mut AppState| {
                s.quit_daemon();
            })),
    )
}

fn settings_button(label: &'static str, on_press: fn(&mut AppState)) -> El {
    el().padding(7.0)
        .radius(6.0)
        .fill(BTN_BG)
        .hover(BTN_HOVER)
        .border(1.0, BORDER_SUBTLE)
        .hit()
        .child(text(label).font(FONT_BUTTON).color(TEXT_MAIN))
        .on_press(on_press)
}
