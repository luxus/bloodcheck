//! Platform-neutral global hotkey bindings, events, parser, and matcher state machine.

use crate::input_types::ModifierKey;
use crate::settings::AppSettings;

/// Platform-neutral physical key identifiers matching `rune::Shortcut` canonical names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HotkeyKey {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Digit0,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    Escape,
    Enter,
    Space,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Right,
    Up,
    Down,
    PrintScreen,
    Minus,
    Equal,
    Comma,
    Period,
    Slash,
    Semicolon,
    Apostrophe,
    LeftBracket,
    RightBracket,
    Backslash,
    Grave,
}

/// Parsed physical keyboard chord matching `rune::Shortcut` canonical strings.
#[allow(
    clippy::struct_excessive_bools,
    reason = "four orthogonal standard keyboard modifiers: ctrl, alt, shift, super"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HotkeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key: HotkeyKey,
}

/// Action bound to a custom chat command or regex hotkey.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MacroAction {
    ChatCommand(String),
    RegexHotkey(String),
}

/// Active global shortcut bindings loaded from [`AppSettings`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HotkeyConfig {
    pub price_check_hold: Option<HotkeyBinding>,
    pub price_check_locked: Option<HotkeyBinding>,
    pub open_settings: Option<HotkeyBinding>,
    pub item_search: Option<HotkeyBinding>,
    pub macros: Vec<(HotkeyBinding, MacroAction)>,
}

impl HotkeyConfig {
    /// Parses all core and custom macro hotkey specs from [`AppSettings`].
    #[must_use]
    pub fn from_settings(settings: &AppSettings) -> Self {
        let mut macros = Vec::new();
        for cmd in &settings.chat_commands {
            if let Some(binding) = cmd.hotkey.as_deref().and_then(parse_hotkey_spec) {
                macros.push((binding, MacroAction::ChatCommand(cmd.id.clone())));
            }
        }
        for rx in &settings.regex_hotkeys {
            if let Some(binding) = rx.hotkey.as_deref().and_then(parse_hotkey_spec) {
                macros.push((binding, MacroAction::RegexHotkey(rx.id.clone())));
            }
        }
        Self {
            price_check_hold: settings.hotkey_hold.as_deref().and_then(parse_hotkey_spec),
            price_check_locked: settings
                .hotkey_locked
                .as_deref()
                .and_then(parse_hotkey_spec),
            open_settings: settings
                .hotkey_settings
                .as_deref()
                .and_then(parse_hotkey_spec),
            item_search: settings
                .hotkey_item_search
                .as_deref()
                .and_then(parse_hotkey_spec),
            macros,
        }
    }
}

/// Semantic hotkey events emitted by [`HotkeyMatcher`] and OS hotkey listeners.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyEvent {
    PriceCheckHoldPressed { held_modifiers: Vec<ModifierKey> },
    PriceCheckHoldReleased,
    PriceCheckLocked { held_modifiers: Vec<ModifierKey> },
    OpenSettings,
    ItemSearch,
    ChatCommand(String),
    RegexHotkey(String),
}

/// Parses a canonical shortcut spec (e.g. `"ctrl+alt+d"`) into a [`HotkeyBinding`].
#[must_use]
pub fn parse_hotkey_spec(raw: &str) -> Option<HotkeyBinding> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key: Option<HotkeyKey> = None;

    for token in trimmed.split('+') {
        let part = token.trim().to_ascii_lowercase();
        if part.is_empty() {
            return None;
        }
        match part.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "super" | "meta" | "logo" | "cmd" => super_key = true,
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(parse_key_name(other)?);
            }
        }
    }

    Some(HotkeyBinding {
        ctrl,
        alt,
        shift,
        super_key,
        key: key?,
    })
}

/// Parses a single canonical key token into a [`HotkeyKey`].
#[allow(
    clippy::too_many_lines,
    reason = "complete 1:1 lookup table matching rune::Shortcut physical key names"
)]
#[must_use]
pub fn parse_key_name(name: &str) -> Option<HotkeyKey> {
    let key = match name {
        "a" | "keya" => HotkeyKey::A,
        "b" | "keyb" => HotkeyKey::B,
        "c" | "keyc" => HotkeyKey::C,
        "d" | "keyd" => HotkeyKey::D,
        "e" | "keye" => HotkeyKey::E,
        "f" | "keyf" => HotkeyKey::F,
        "g" | "keyg" => HotkeyKey::G,
        "h" | "keyh" => HotkeyKey::H,
        "i" | "keyi" => HotkeyKey::I,
        "j" | "keyj" => HotkeyKey::J,
        "k" | "keyk" => HotkeyKey::K,
        "l" | "keyl" => HotkeyKey::L,
        "m" | "keym" => HotkeyKey::M,
        "n" | "keyn" => HotkeyKey::N,
        "o" | "keyo" => HotkeyKey::O,
        "p" | "keyp" => HotkeyKey::P,
        "q" | "keyq" => HotkeyKey::Q,
        "r" | "keyr" => HotkeyKey::R,
        "s" | "keys" => HotkeyKey::S,
        "t" | "keyt" => HotkeyKey::T,
        "u" | "keyu" => HotkeyKey::U,
        "v" | "keyv" => HotkeyKey::V,
        "w" | "keyw" => HotkeyKey::W,
        "x" | "keyx" => HotkeyKey::X,
        "y" | "keyy" => HotkeyKey::Y,
        "z" | "keyz" => HotkeyKey::Z,
        "0" | "digit0" => HotkeyKey::Digit0,
        "1" | "digit1" => HotkeyKey::Digit1,
        "2" | "digit2" => HotkeyKey::Digit2,
        "3" | "digit3" => HotkeyKey::Digit3,
        "4" | "digit4" => HotkeyKey::Digit4,
        "5" | "digit5" => HotkeyKey::Digit5,
        "6" | "digit6" => HotkeyKey::Digit6,
        "7" | "digit7" => HotkeyKey::Digit7,
        "8" | "digit8" => HotkeyKey::Digit8,
        "9" | "digit9" => HotkeyKey::Digit9,
        "f1" => HotkeyKey::F1,
        "f2" => HotkeyKey::F2,
        "f3" => HotkeyKey::F3,
        "f4" => HotkeyKey::F4,
        "f5" => HotkeyKey::F5,
        "f6" => HotkeyKey::F6,
        "f7" => HotkeyKey::F7,
        "f8" => HotkeyKey::F8,
        "f9" => HotkeyKey::F9,
        "f10" => HotkeyKey::F10,
        "f11" => HotkeyKey::F11,
        "f12" => HotkeyKey::F12,
        "f13" => HotkeyKey::F13,
        "f14" => HotkeyKey::F14,
        "f15" => HotkeyKey::F15,
        "f16" => HotkeyKey::F16,
        "f17" => HotkeyKey::F17,
        "f18" => HotkeyKey::F18,
        "f19" => HotkeyKey::F19,
        "f20" => HotkeyKey::F20,
        "f21" => HotkeyKey::F21,
        "f22" => HotkeyKey::F22,
        "f23" => HotkeyKey::F23,
        "f24" => HotkeyKey::F24,
        "escape" | "esc" => HotkeyKey::Escape,
        "enter" | "return" => HotkeyKey::Enter,
        "space" => HotkeyKey::Space,
        "tab" => HotkeyKey::Tab,
        "backspace" => HotkeyKey::Backspace,
        "delete" => HotkeyKey::Delete,
        "insert" => HotkeyKey::Insert,
        "home" => HotkeyKey::Home,
        "end" => HotkeyKey::End,
        "pageup" => HotkeyKey::PageUp,
        "pagedown" => HotkeyKey::PageDown,
        "left" | "arrowleft" => HotkeyKey::Left,
        "right" | "arrowright" => HotkeyKey::Right,
        "up" | "arrowup" => HotkeyKey::Up,
        "down" | "arrowdown" => HotkeyKey::Down,
        "printscreen" | "print" | "prtsc" => HotkeyKey::PrintScreen,
        "minus" | "-" => HotkeyKey::Minus,
        "equal" | "=" => HotkeyKey::Equal,
        "comma" | "," => HotkeyKey::Comma,
        "period" | "." => HotkeyKey::Period,
        "slash" | "/" => HotkeyKey::Slash,
        "semicolon" | ";" => HotkeyKey::Semicolon,
        "quote" | "'" => HotkeyKey::Apostrophe,
        "bracketleft" | "[" => HotkeyKey::LeftBracket,
        "bracketright" | "]" => HotkeyKey::RightBracket,
        "backslash" | "\\" => HotkeyKey::Backslash,
        "backquote" | "`" => HotkeyKey::Grave,
        _ => return None,
    };
    Some(key)
}

/// Platform-neutral key event passed into [`HotkeyMatcher`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyInput {
    Modifier(ModifierKey),
    Key(HotkeyKey),
}

const ORDERED_MODIFIERS: [ModifierKey; 8] = [
    ModifierKey::LeftCtrl,
    ModifierKey::RightCtrl,
    ModifierKey::LeftAlt,
    ModifierKey::RightAlt,
    ModifierKey::LeftShift,
    ModifierKey::RightShift,
    ModifierKey::LeftMeta,
    ModifierKey::RightMeta,
];

const fn modifier_index(modifier: ModifierKey) -> usize {
    match modifier {
        ModifierKey::LeftCtrl => 0,
        ModifierKey::RightCtrl => 1,
        ModifierKey::LeftAlt => 2,
        ModifierKey::RightAlt => 3,
        ModifierKey::LeftShift => 4,
        ModifierKey::RightShift => 5,
        ModifierKey::LeftMeta => 6,
        ModifierKey::RightMeta => 7,
    }
}

const fn key_bit(key: HotkeyKey) -> u128 {
    1u128 << (key as u8)
}

/// Pure, testable state machine matching raw key press/release events against [`HotkeyConfig`].
#[derive(Clone, Debug)]
pub struct HotkeyMatcher {
    config: HotkeyConfig,
    held_mods: [bool; 8],
    held_keys: u128,
    hold_active: bool,
    hold_key: Option<HotkeyKey>,
}

impl HotkeyMatcher {
    /// Creates a new matcher with no keys held.
    #[must_use]
    pub const fn new(config: HotkeyConfig) -> Self {
        Self {
            config,
            held_mods: [false; 8],
            held_keys: 0,
            hold_active: false,
            hold_key: None,
        }
    }

    /// Replaces the active shortcut configuration, releasing any active hold session.
    pub fn set_config(&mut self, config: HotkeyConfig) -> Option<HotkeyEvent> {
        self.config = config;
        if self.hold_active {
            self.hold_active = false;
            self.hold_key = None;
            Some(HotkeyEvent::PriceCheckHoldReleased)
        } else {
            None
        }
    }

    /// Clears an active hold session without emitting a release event.
    pub fn cancel_hold(&mut self) {
        self.hold_active = false;
        self.hold_key = None;
    }

    /// Returns whether `key` is currently tracked as held down.
    #[must_use]
    pub const fn is_key_held(&self, key: HotkeyKey) -> bool {
        (self.held_keys & key_bit(key)) != 0
    }

    /// Returns the currently held physical modifier keys in deterministic order.
    #[must_use]
    pub fn held_modifiers(&self) -> Vec<ModifierKey> {
        ORDERED_MODIFIERS
            .iter()
            .zip(self.held_mods.iter())
            .filter_map(|(&modifier, &is_held)| is_held.then_some(modifier))
            .collect()
    }

    /// Returns whether a hold-to-peek session is currently active.
    #[must_use]
    pub const fn is_hold_active(&self) -> bool {
        self.hold_active
    }

    /// Feeds one key press (`pressed = true`) or release (`pressed = false`) event.
    pub fn handle_input(&mut self, input: HotkeyInput, pressed: bool) -> Option<HotkeyEvent> {
        match input {
            HotkeyInput::Modifier(modifier) => {
                self.held_mods[modifier_index(modifier)] = pressed;
                if !pressed
                    && self.hold_active
                    && let Some(binding) = self.config.price_check_hold
                    && !self.modifiers_match(binding)
                {
                    self.hold_active = false;
                    self.hold_key = None;
                    return Some(HotkeyEvent::PriceCheckHoldReleased);
                }
                None
            }
            HotkeyInput::Key(key) => {
                let bit = key_bit(key);
                if !pressed {
                    self.held_keys &= !bit;
                    if self.hold_active && self.hold_key == Some(key) {
                        self.hold_active = false;
                        self.hold_key = None;
                        return Some(HotkeyEvent::PriceCheckHoldReleased);
                    }
                    return None;
                }

                // Ignore OS key-repeat events while the key is already down.
                if (self.held_keys & bit) != 0 {
                    return None;
                }
                self.held_keys |= bit;

                if let Some(binding) = self.config.price_check_hold
                    && key == binding.key
                    && self.modifiers_match(binding)
                {
                    self.hold_active = true;
                    self.hold_key = Some(key);
                    return Some(HotkeyEvent::PriceCheckHoldPressed {
                        held_modifiers: self.held_modifiers(),
                    });
                }

                if let Some(binding) = self.config.price_check_locked
                    && key == binding.key
                    && self.modifiers_match(binding)
                {
                    return Some(HotkeyEvent::PriceCheckLocked {
                        held_modifiers: self.held_modifiers(),
                    });
                }

                if let Some(binding) = self.config.open_settings
                    && key == binding.key
                    && self.modifiers_match(binding)
                {
                    return Some(HotkeyEvent::OpenSettings);
                }

                if let Some(binding) = self.config.item_search
                    && key == binding.key
                    && self.modifiers_match(binding)
                {
                    return Some(HotkeyEvent::ItemSearch);
                }

                for (binding, action) in &self.config.macros {
                    if key == binding.key && self.modifiers_match(*binding) {
                        return Some(match action {
                            MacroAction::ChatCommand(id) => HotkeyEvent::ChatCommand(id.clone()),
                            MacroAction::RegexHotkey(id) => HotkeyEvent::RegexHotkey(id.clone()),
                        });
                    }
                }

                None
            }
        }
    }

    const fn modifiers_match(&self, binding: HotkeyBinding) -> bool {
        let ctrl = self.held_mods[0] || self.held_mods[1];
        let alt = self.held_mods[2] || self.held_mods[3];
        let shift = self.held_mods[4] || self.held_mods[5];
        let super_key = self.held_mods[6] || self.held_mods[7];
        ctrl == binding.ctrl
            && alt == binding.alt
            && shift == binding.shift
            && super_key == binding.super_key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_repeated_presses_for_hold_locked_and_macros() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));

        assert_eq!(
            matcher.handle_input(HotkeyInput::Modifier(ModifierKey::LeftCtrl), true),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), true),
            Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: vec![ModifierKey::LeftCtrl],
            })
        );
        assert!(matcher.is_key_held(HotkeyKey::D));
        for _ in 0..5 {
            assert_eq!(
                matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), true),
                None
            );
        }
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), false),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        assert!(!matcher.is_key_held(HotkeyKey::D));

        // Locked chord ignores repeats until released and re-pressed.
        assert_eq!(
            matcher.handle_input(HotkeyInput::Modifier(ModifierKey::LeftAlt), true),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), true),
            Some(HotkeyEvent::PriceCheckLocked {
                held_modifiers: vec![ModifierKey::LeftCtrl, ModifierKey::LeftAlt],
            })
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), true),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), false),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Modifier(ModifierKey::LeftAlt), false),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Modifier(ModifierKey::LeftCtrl), false),
            None
        );

        // Chat macro ignores repeats until released.
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::F5), true),
            Some(HotkeyEvent::ChatCommand("hideout".into()))
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::F5), true),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::F5), false),
            None
        );
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::F5), true),
            Some(HotkeyEvent::ChatCommand("hideout".into()))
        );
    }

    #[test]
    fn cancel_hold_suppresses_subsequent_release() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));
        matcher.handle_input(HotkeyInput::Modifier(ModifierKey::LeftCtrl), true);
        assert!(matches!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), true),
            Some(HotkeyEvent::PriceCheckHoldPressed { .. })
        ));
        matcher.cancel_hold();
        assert!(!matcher.is_hold_active());
        assert_eq!(
            matcher.handle_input(HotkeyInput::Key(HotkeyKey::D), false),
            None
        );
    }
}
