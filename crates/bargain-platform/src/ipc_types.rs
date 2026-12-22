//! Cross-platform trigger IPC command wire types.

use crate::settings::is_valid_macro_id;

/// Commands accepted over the local `bargain_poe2` trigger channel (Unix socket / Named Pipe).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerCommand {
    PriceCheck,
    PriceCheckHold,
    PriceCheckHoldRelease,
    PriceCheckLocked,
    ChatCommand(String),
    RegexHotkey(String),
    ToggleOverlay,
    ItemSearch,
    Settings,
    ReloadCredentials,
    Ping,
    Quit,
}

impl TriggerCommand {
    /// Parses a CLI or IPC command string.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if let Some(id) = trimmed.strip_prefix("chat:") {
            return is_valid_macro_id(id).then(|| Self::ChatCommand(id.to_owned()));
        }
        if let Some(id) = trimmed.strip_prefix("regex:") {
            return is_valid_macro_id(id).then(|| Self::RegexHotkey(id.to_owned()));
        }
        match trimmed {
            "price-check" => Some(Self::PriceCheck),
            "price-check-hold" => Some(Self::PriceCheckHold),
            "price-check-hold-release" => Some(Self::PriceCheckHoldRelease),
            "price-check-locked" => Some(Self::PriceCheckLocked),
            "toggle" => Some(Self::ToggleOverlay),
            "item-search" => Some(Self::ItemSearch),
            "settings" => Some(Self::Settings),
            "reload-credentials" => Some(Self::ReloadCredentials),
            "ping" => Some(Self::Ping),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }

    /// Wire representation written over the local IPC channel.
    #[must_use]
    pub fn as_wire(&self) -> String {
        match self {
            Self::PriceCheck => "price-check".to_owned(),
            Self::PriceCheckHold => "price-check-hold".to_owned(),
            Self::PriceCheckHoldRelease => "price-check-hold-release".to_owned(),
            Self::PriceCheckLocked => "price-check-locked".to_owned(),
            Self::ChatCommand(id) => format!("chat:{id}"),
            Self::RegexHotkey(id) => format!("regex:{id}"),
            Self::ToggleOverlay => "toggle".to_owned(),
            Self::ItemSearch => "item-search".to_owned(),
            Self::Settings => "settings".to_owned(),
            Self::ReloadCredentials => "reload-credentials".to_owned(),
            Self::Ping => "ping".to_owned(),
            Self::Quit => "quit".to_owned(),
        }
    }
}
