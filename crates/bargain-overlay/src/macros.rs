//! UI state types and helpers for tabbed Settings, Chat Commands, and Regex Hotkeys.

use anomaly_rune_ui::ShortcutRecorderState;
use bargain_platform::{ChatCommand, RegexHotkey, default_chat_commands};
use rune::{Shortcut, ShortcutError, TextEdit};

use crate::state::AppState;
use crate::worker::WorkerCommand;

const MAX_MACRO_UI_ENTRIES: usize = 32;

/// Active section selected in the `SettingsShell` sidebar / compact tab bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    General,
    Shortcuts,
    ChatCommands,
    RegexHotkeys,
    Account,
}

impl SettingsTab {
    /// Window title displayed in the `SettingsShell` pane header.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Shortcuts => "Shortcuts",
            Self::ChatCommands => "Chat Commands",
            Self::RegexHotkeys => "Regex Hotkeys",
            Self::Account => "PoE 2 Account",
        }
    }

    /// Monochrome sidebar/tab icon for this Settings section.
    #[must_use]
    pub const fn icon(self) -> &'static rune::Icon {
        match self {
            Self::General => &crate::icons::SLIDERS,
            Self::Shortcuts => &crate::icons::KEYBOARD,
            Self::ChatCommands => &crate::icons::MESSAGE,
            Self::RegexHotkeys => &crate::icons::SEARCH,
            Self::Account => &crate::icons::USER_SHIELD,
        }
    }
}

/// Editable UI row for a single [`ChatCommand`].
pub struct ChatCommandRow {
    pub id: String,
    pub command: TextEdit,
    pub hotkey: ShortcutRecorderState,
    pub submit: bool,
}

impl ChatCommandRow {
    /// Creates an editable UI row from a persisted [`ChatCommand`].
    #[must_use]
    pub fn from_config(cfg: &ChatCommand) -> Self {
        Self {
            id: cfg.id.clone(),
            command: TextEdit::new(cfg.command.clone()),
            hotkey: recorder_from_spec(cfg.hotkey.as_deref()),
            submit: cfg.submit,
        }
    }

    /// Converts the row back into a persisted [`ChatCommand`].
    #[must_use]
    pub fn to_config(&self) -> ChatCommand {
        ChatCommand {
            id: self.id.clone(),
            command: self.command.text.clone(),
            hotkey: self.hotkey.shortcut().map(ToString::to_string),
            submit: self.submit,
        }
    }
}

/// Editable UI row for a single [`RegexHotkey`].
pub struct RegexHotkeyRow {
    pub id: String,
    pub label: TextEdit,
    pub pattern: TextEdit,
    pub hotkey: ShortcutRecorderState,
    pub paste: bool,
}

impl RegexHotkeyRow {
    /// Creates an editable UI row from a persisted [`RegexHotkey`].
    #[must_use]
    pub fn from_config(cfg: &RegexHotkey) -> Self {
        Self {
            id: cfg.id.clone(),
            label: TextEdit::new(cfg.label.clone()),
            pattern: TextEdit::new(cfg.pattern.clone()),
            hotkey: recorder_from_spec(cfg.hotkey.as_deref()),
            paste: cfg.paste,
        }
    }

    /// Converts the row back into a persisted [`RegexHotkey`].
    #[must_use]
    pub fn to_config(&self) -> RegexHotkey {
        RegexHotkey {
            id: self.id.clone(),
            label: self.label.text.clone(),
            pattern: self.pattern.text.clone(),
            hotkey: self.hotkey.shortcut().map(ToString::to_string),
            paste: self.paste,
        }
    }
}

pub(crate) fn recorder_from_spec(spec: Option<&str>) -> ShortcutRecorderState {
    ShortcutRecorderState::new(spec.and_then(|raw| raw.parse::<Shortcut>().ok()))
}

/// Builds default editable chat-command rows matching Sidekick presets.
#[must_use]
pub fn default_chat_command_rows() -> Vec<ChatCommandRow> {
    default_chat_commands()
        .iter()
        .map(ChatCommandRow::from_config)
        .collect()
}

/// Generates a unique `[a-z0-9_-]` ID not already present in `existing`.
fn next_unique_id(prefix: &str, existing: impl Iterator<Item = String>) -> String {
    let used: Vec<String> = existing.collect();
    let mut n = 1usize;
    loop {
        let candidate = format!("{prefix}_{n}");
        if !used.iter().any(|id| id == &candidate) {
            return candidate;
        }
        n += 1;
    }
}

impl AppState {
    /// Switches the active Settings pane after flushing any pending credential or path edits.
    pub fn set_active_tab(&mut self, tab: SettingsTab) {
        self.commit_client_txt();
        self.commit_credentials();
        self.editing_poesessid = false;
        self.editing_cf_clearance = false;
        self.cf_clearance_draft = rune::SecretInput::empty();
        self.active_tab = tab;
    }

    /// Converts current editable chat command rows to persisted configs.
    #[must_use]
    pub fn chat_command_configs(&self) -> Vec<ChatCommand> {
        self.chat_commands
            .iter()
            .map(ChatCommandRow::to_config)
            .collect()
    }

    /// Converts current editable regex hotkey rows to persisted configs.
    #[must_use]
    pub fn regex_hotkey_configs(&self) -> Vec<RegexHotkey> {
        self.regex_hotkeys
            .iter()
            .map(RegexHotkeyRow::to_config)
            .collect()
    }

    /// Adds a blank custom chat command row.
    pub fn add_chat_command(&mut self) {
        if self.chat_commands.len() >= MAX_MACRO_UI_ENTRIES {
            self.notify(
                format!("Maximum of {MAX_MACRO_UI_ENTRIES} chat commands reached."),
                true,
            );
            return;
        }
        let id = next_unique_id("cmd", self.chat_commands.iter().map(|r| r.id.clone()));
        self.chat_commands.push(ChatCommandRow {
            id,
            command: TextEdit::new("/"),
            hotkey: ShortcutRecorderState::new(None),
            submit: true,
        });
        self.dispatch_macros_update();
    }

    /// Removes a chat command row by ID and persists immediately.
    pub fn remove_chat_command(&mut self, id: &str) {
        let before = self.chat_commands.len();
        self.chat_commands.retain(|row| row.id != id);
        if self.chat_commands.len() != before {
            self.dispatch_macros_update();
        }
    }

    /// Restores the built-in Sidekick-style chat command defaults and persists immediately.
    pub fn reset_chat_commands(&mut self) {
        self.chat_commands = default_chat_command_rows();
        self.dispatch_macros_update();
    }

    /// Toggles automatic `Enter` submission for a chat command row and persists immediately.
    pub fn toggle_chat_submit(&mut self, id: &str, submit: bool) {
        if let Some(row) = self.chat_commands.iter_mut().find(|r| r.id == id) {
            row.submit = submit;
            self.dispatch_macros_update();
        }
    }

    /// Adds a new blank regex hotkey row.
    pub fn add_regex_hotkey(&mut self) {
        if self.regex_hotkeys.len() >= MAX_MACRO_UI_ENTRIES {
            self.notify(
                format!("Maximum of {MAX_MACRO_UI_ENTRIES} regex hotkeys reached."),
                true,
            );
            return;
        }
        let id = next_unique_id("rx", self.regex_hotkeys.iter().map(|r| r.id.clone()));
        self.regex_hotkeys.push(RegexHotkeyRow {
            id,
            label: TextEdit::new("New regex"),
            pattern: TextEdit::new(""),
            hotkey: ShortcutRecorderState::new(None),
            paste: false,
        });
        self.dispatch_macros_update();
    }

    /// Removes a regex hotkey row by ID and persists immediately.
    pub fn remove_regex_hotkey(&mut self, id: &str) {
        let before = self.regex_hotkeys.len();
        self.regex_hotkeys.retain(|row| row.id != id);
        if self.regex_hotkeys.len() != before {
            self.dispatch_macros_update();
        }
    }

    /// Toggles automatic `Ctrl+V` paste after copying a regex hotkey.
    pub fn toggle_regex_paste(&mut self, id: &str, paste: bool) {
        if let Some(row) = self.regex_hotkeys.iter_mut().find(|r| r.id == id) {
            row.paste = paste;
            self.dispatch_macros_update();
        }
    }

    /// Copies the regex pattern for the row with `id` to the system clipboard.
    pub fn copy_regex_hotkey(&mut self, id: &str) {
        let Some(row) = self.regex_hotkeys.iter().find(|r| r.id == id) else {
            return;
        };
        let pattern = row.pattern.text.trim().to_owned();
        if pattern.is_empty() {
            self.notify("Regex pattern is empty.", true);
            return;
        }
        let label = row.label.text.trim().to_owned();
        let notice = if label.is_empty() {
            "Copied regex to clipboard.".to_owned()
        } else {
            format!("Copied regex \"{label}\" to clipboard.")
        };
        let Some(tx) = &self.worker_tx else {
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx.send(WorkerCommand::CopyText(pattern)).is_err() {
            self.notify("Worker thread stopped", true);
        } else {
            self.notify(notice, false);
        }
    }

    /// Applies a hotkey change for a chat command or regex hotkey and reloads global binds.
    ///
    /// # Errors
    /// Returns [`ShortcutError::Backend`] if the worker channel is unavailable.
    pub fn apply_macros_hotkey_change(&mut self) -> Result<(), ShortcutError> {
        let Some(tx) = &self.worker_tx else {
            return Err(ShortcutError::Backend("Worker thread unavailable".into()));
        };
        tx.send(WorkerCommand::UpdateMacros {
            chat_commands: self.chat_command_configs(),
            regex_hotkeys: self.regex_hotkey_configs(),
        })
        .map_err(|_| ShortcutError::Backend("Worker thread stopped".into()))
    }

    /// Persists the current chat command and regex hotkey lists and reloads global binds.
    pub fn dispatch_macros_update(&mut self) {
        let Some(tx) = &self.worker_tx else {
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx
            .send(WorkerCommand::UpdateMacros {
                chat_commands: self.chat_command_configs(),
                regex_hotkeys: self.regex_hotkey_configs(),
            })
            .is_err()
        {
            self.notify("Worker thread stopped", true);
        }
    }
}
