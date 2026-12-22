//! Sidekick-inspired `Chat Commands` and `Regex Hotkeys` Settings tab builders.

use anomaly_rune_ui::{
    Button, ButtonSize, ButtonTone, Callout, Paint, SettingsRow, ShortcutRecorder, SurfaceLevel,
    page, surface,
};
use rune::{El, col, el, icon, row, spacer, text, text_input};

use crate::icons;
use crate::state::AppState;

const COMMON_COMMANDS: [(&str, &str); 6] = [
    ("/hideout", "Go to your hideout"),
    ("/leave", "Leave the current party"),
    ("/exit", "Exit to character screen"),
    ("/invite @last", "Invite last whisper sender"),
    ("/kick @last", "Kick last whisper sender"),
    ("@last", "Character name of the last whisper received"),
];

/// Builds the `Chat Commands` settings tab body.
#[must_use]
pub fn chat_commands_tab(state: &AppState, p: Paint) -> El {
    let mut ref_rows = col().w_full().px(p.m.gutter).py(10.0).gap(6.0);
    for (cmd, desc) in COMMON_COMMANDS {
        let badge = el()
            .px(7.0)
            .py(2.0)
            .fill(p.k.c.surface_weak)
            .radius(p.m.radii.sm)
            .child(text(cmd).font(p.tabular(p.description())).color(p.text()));
        ref_rows = ref_rows.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(el().w(128.0).child(badge))
                .child(text(desc).font(p.description()).color(p.muted())),
        );
    }

    let reference_card =
        crate::themes::themed_surface(ref_rows, p, SurfaceLevel::Card, p.m.radii.lg);
    let reference = crate::themes::ThemedSection::new("chat-common", "Common Commands")
        .icon(&icons::TERMINAL)
        .caption("Executed via clipboard + Enter / Ctrl+V")
        .below(reference_card)
        .build(p);

    let add_btn = Button::new("Add command")
        .key("chat-add-btn")
        .help("Add a new in-game chat command hotkey")
        .tone(ButtonTone::Primary)
        .size(ButtonSize::Small)
        .on_press(AppState::add_chat_command)
        .build(p);
    let reset_btn = Button::new("Reset defaults")
        .key("chat-reset-btn")
        .help("Restore default /hideout (F5) and /leave (F4) commands")
        .tone(ButtonTone::Ghost)
        .size(ButtonSize::Small)
        .on_press(AppState::reset_chat_commands)
        .build(p);

    let header_bar = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            icon(&icons::MESSAGE, 14.0)
                .color(p.k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(text("Configured Commands").font(p.strong()).color(p.text()))
        .child(spacer())
        .child(reset_btn)
        .child(add_btn);

    let mut list = col()
        .key("chat-commands-list")
        .w_full()
        .gap(8.0)
        .child(header_bar);
    if state.chat_commands.is_empty() {
        list = list.child(
            Callout::info("chat-empty", "No chat commands configured")
                .description("Click \"Add command\" or \"Reset defaults\" to restore /hideout (F5) and /leave (F4).")
                .build(p),
        );
    } else {
        for (idx, entry) in state.chat_commands.iter().enumerate() {
            list = list.child(chat_command_card(idx, entry, p));
        }
    }

    page(p, "chat-commands-page", [reference, list])
}

fn chat_command_card(idx: usize, entry: &crate::macros::ChatCommandRow, p: Paint) -> El {
    let id_for_edit = entry.id.clone();
    let id_for_rec = entry.id.clone();
    let id_for_submit = entry.id.clone();
    let id_for_remove = entry.id.clone();

    let cmd_input = surface::control_field(
        el().w_full().px(8.0).py(5.0).child(
            text_input(&entry.command, p.tabular(p.row_title()))
                .key(format!("chat-cmd-input-{}", entry.id))
                .label("Chat command")
                .single_line()
                .placeholder("/hideout", p.faint())
                .color(p.text())
                .on_edit(move |s: &mut AppState| {
                    s.chat_commands
                        .iter_mut()
                        .find(|r| r.id == id_for_edit)
                        .map_or(&mut s.text_fallback, |r| &mut r.command)
                })
                .on_submit(|s: &mut AppState, _| s.dispatch_macros_update())
                .on_focus_lost(|s: &mut AppState, _| s.dispatch_macros_update()),
        ),
        p,
        p.m.radii.md,
        false,
    );

    let recorder = ShortcutRecorder::new(
        format!("chat-rec-{}", entry.id),
        &entry.hotkey,
        move |s: &mut AppState| {
            s.chat_commands
                .iter_mut()
                .find(|r| r.id == id_for_rec)
                .map_or(&mut s.recorder_fallback, |r| &mut r.hotkey)
        },
    )
    .inline()
    .label(format!("Chat command shortcut {}", idx + 1))
    .clearable(true)
    .on_change(|s: &mut AppState, _, _| s.apply_macros_hotkey_change())
    .build(p);

    let top = row()
        .w_full()
        .px(p.m.gutter)
        .pt(12.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(140.0)
                .gap(4.0)
                .child(text("Command").font(p.description()).color(p.muted()))
                .child(cmd_input),
        )
        .child(
            col()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .child(spacer())
                        .child(text("Keybind").font(p.description()).color(p.muted())),
                )
                .child(recorder),
        );

    let submit_row = SettingsRow::new(format!("chat-submit-{}", entry.id), "Submit command")
        .description("Presses Enter automatically after pasting.")
        .switch(entry.submit, move |s: &mut AppState, on| {
            s.toggle_chat_submit(&id_for_submit, on);
        })
        .build(p);

    let remove_btn = Button::new("Remove")
        .key(format!("chat-remove-{}", entry.id))
        .help("Delete this chat command")
        .tone(ButtonTone::Danger)
        .size(ButtonSize::Small)
        .on_press(move |s: &mut AppState| s.remove_chat_command(&id_for_remove))
        .build(p);

    let divider = el().w_full().h(p.hair.max(0.5)).fill(p.k.c.border_muted);

    let card = col()
        .key(format!("chat-card-{}", entry.id))
        .w_full()
        .gap(10.0)
        .child(top)
        .child(divider)
        .child(
            row()
                .w_full()
                .pr(p.m.gutter)
                .pb(4.0)
                .gap(8.0)
                .center_y()
                .child(el().grow(1.0).min_w(0.0).child(submit_row))
                .child(remove_btn),
        );

    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

/// Builds the `Regex Hotkeys` settings tab body (simple list, no generator).
#[must_use]
pub fn regex_hotkeys_tab(state: &AppState, p: Paint) -> El {
    let add_btn = Button::new("Add regex")
        .key("regex-add-btn")
        .help("Add a new saved regex string")
        .tone(ButtonTone::Primary)
        .size(ButtonSize::Small)
        .on_press(AppState::add_regex_hotkey)
        .build(p);

    let intro = Callout::info("regex-intro", "Saved Regex Strings")
        .description(
            "Copy any regex with one click or bind a key to copy it while PoE 2 is focused. Enable \"Auto-paste\" only if you focus an in-game search bar first.",
        )
        .build(p);

    let header_bar = row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            icon(&icons::SEARCH, 14.0)
                .color(p.k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(text("Regex Hotkeys").font(p.strong()).color(p.text()))
        .child(spacer())
        .child(add_btn);

    let mut list = col()
        .key("regex-hotkeys-list")
        .w_full()
        .gap(8.0)
        .child(header_bar);
    if state.regex_hotkeys.is_empty() {
        list = list.child(
            Callout::info("regex-empty", "No regex hotkeys yet")
                .description(
                    "Click \"Add regex\" to save stash/vendor/map search strings with optional keybinds.",
                )
                .build(p),
        );
    } else {
        for (idx, entry) in state.regex_hotkeys.iter().enumerate() {
            list = list.child(regex_hotkey_card(idx, entry, p));
        }
    }

    page(p, "regex-hotkeys-page", [intro, list])
}

fn regex_text_field(
    key: String,
    label: &'static str,
    placeholder: &'static str,
    edit: &rune::TextEdit,
    style: rune::TextStyle,
    on_edit: impl Fn(&mut AppState) -> &mut rune::TextEdit + 'static,
    p: Paint,
) -> El {
    surface::control_field(
        el().w_full().px(8.0).py(5.0).child(
            text_input(edit, style)
                .key(key)
                .label(label)
                .single_line()
                .placeholder(placeholder, p.faint())
                .color(p.text())
                .on_edit(on_edit)
                .on_submit(|s: &mut AppState, _| s.dispatch_macros_update())
                .on_focus_lost(|s: &mut AppState, _| s.dispatch_macros_update()),
        ),
        p,
        p.m.radii.md,
        false,
    )
}

fn regex_hotkey_card(idx: usize, entry: &crate::macros::RegexHotkeyRow, p: Paint) -> El {
    let id_for_label = entry.id.clone();
    let id_for_pattern = entry.id.clone();
    let id_for_rec = entry.id.clone();
    let id_for_paste = entry.id.clone();
    let id_for_copy = entry.id.clone();
    let id_for_remove = entry.id.clone();

    let label_input = regex_text_field(
        format!("rx-label-{}", entry.id),
        "Regex label",
        "Waystones",
        &entry.label,
        p.row_title(),
        move |s: &mut AppState| {
            s.regex_hotkeys
                .iter_mut()
                .find(|r| r.id == id_for_label)
                .map_or(&mut s.text_fallback, |r| &mut r.label)
        },
        p,
    );
    let pattern_input = regex_text_field(
        format!("rx-pattern-{}", entry.id),
        "Regex pattern",
        r"!elem|!no regen",
        &entry.pattern,
        p.tabular(p.description()),
        move |s: &mut AppState| {
            s.regex_hotkeys
                .iter_mut()
                .find(|r| r.id == id_for_pattern)
                .map_or(&mut s.text_fallback, |r| &mut r.pattern)
        },
        p,
    );

    let recorder = ShortcutRecorder::new(
        format!("rx-rec-{}", entry.id),
        &entry.hotkey,
        move |s: &mut AppState| {
            s.regex_hotkeys
                .iter_mut()
                .find(|r| r.id == id_for_rec)
                .map_or(&mut s.recorder_fallback, |r| &mut r.hotkey)
        },
    )
    .inline()
    .label(format!("Regex shortcut {}", idx + 1))
    .clearable(true)
    .on_change(|s: &mut AppState, _, _| s.apply_macros_hotkey_change())
    .build(p);

    let top = row()
        .w_full()
        .px(p.m.gutter)
        .pt(12.0)
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(140.0)
                .gap(4.0)
                .child(text("Label").font(p.description()).color(p.muted()))
                .child(label_input),
        )
        .child(
            col()
                .gap(4.0)
                .child(
                    row()
                        .w_full()
                        .child(spacer())
                        .child(text("Keybind").font(p.description()).color(p.muted())),
                )
                .child(recorder),
        );

    let pattern_col = col()
        .w_full()
        .px(p.m.gutter)
        .gap(4.0)
        .child(text("Regex").font(p.description()).color(p.muted()))
        .child(pattern_input);

    let divider = el().w_full().h(p.hair.max(0.5)).fill(p.k.c.border_muted);

    let card = col()
        .key(format!("rx-card-{}", entry.id))
        .w_full()
        .gap(10.0)
        .child(top)
        .child(pattern_col)
        .child(divider)
        .child(regex_card_footer(
            &entry.id,
            entry.paste,
            id_for_paste,
            id_for_copy,
            id_for_remove,
            p,
        ));

    crate::themes::themed_surface(card, p, SurfaceLevel::Card, p.m.radii.lg)
}

fn regex_card_footer(
    id: &str,
    paste: bool,
    id_for_paste: String,
    id_for_copy: String,
    id_for_remove: String,
    p: Paint,
) -> El {
    let paste_row = SettingsRow::new(format!("rx-paste-{id}"), "Auto-paste (Ctrl+V)")
        .description("Also presses Ctrl+V right after copying.")
        .switch(paste, move |s: &mut AppState, on| {
            s.toggle_regex_paste(&id_for_paste, on);
        })
        .build(p);

    let copy_btn = Button::new("Copy")
        .key(format!("rx-copy-{id}"))
        .help("Copy this regex string to clipboard")
        .tone(ButtonTone::Neutral)
        .size(ButtonSize::Small)
        .on_press(move |s: &mut AppState| s.copy_regex_hotkey(&id_for_copy))
        .build(p);

    let remove_btn = Button::new("Remove")
        .key(format!("rx-remove-{id}"))
        .help("Delete this saved regex")
        .tone(ButtonTone::Danger)
        .size(ButtonSize::Small)
        .on_press(move |s: &mut AppState| s.remove_regex_hotkey(&id_for_remove))
        .build(p);

    row()
        .w_full()
        .pr(p.m.gutter)
        .pb(4.0)
        .gap(6.0)
        .center_y()
        .child(el().grow(1.0).min_w(0.0).child(paste_row))
        .child(copy_btn)
        .child(remove_btn)
}
