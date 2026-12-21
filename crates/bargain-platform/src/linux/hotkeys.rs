//! Passive cross-compositor global hotkey listener backed by Linux `evdev`.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use evdev::{Device, EventType, KeyCode};

use crate::error::PlatformError;
use crate::linux::uinput::ModifierKey;
use crate::settings::AppSettings;

const RESCAN_INTERVAL: Duration = Duration::from_secs(5);
const SELF_DEVICE_MARKER: &str = "bargain_poe2";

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
    pub key: KeyCode,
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

/// Semantic hotkey events emitted by [`HotkeyMatcher`] and [`EvdevHotkeyListener`].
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
    let mut key: Option<KeyCode> = None;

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

#[allow(
    clippy::too_many_lines,
    reason = "complete 1:1 lookup table matching rune::Shortcut physical key names"
)]
fn parse_key_name(name: &str) -> Option<KeyCode> {
    let code = match name {
        "a" | "keya" => KeyCode::KEY_A,
        "b" | "keyb" => KeyCode::KEY_B,
        "c" | "keyc" => KeyCode::KEY_C,
        "d" | "keyd" => KeyCode::KEY_D,
        "e" | "keye" => KeyCode::KEY_E,
        "f" | "keyf" => KeyCode::KEY_F,
        "g" | "keyg" => KeyCode::KEY_G,
        "h" | "keyh" => KeyCode::KEY_H,
        "i" | "keyi" => KeyCode::KEY_I,
        "j" | "keyj" => KeyCode::KEY_J,
        "k" | "keyk" => KeyCode::KEY_K,
        "l" | "keyl" => KeyCode::KEY_L,
        "m" | "keym" => KeyCode::KEY_M,
        "n" | "keyn" => KeyCode::KEY_N,
        "o" | "keyo" => KeyCode::KEY_O,
        "p" | "keyp" => KeyCode::KEY_P,
        "q" | "keyq" => KeyCode::KEY_Q,
        "r" | "keyr" => KeyCode::KEY_R,
        "s" | "keys" => KeyCode::KEY_S,
        "t" | "keyt" => KeyCode::KEY_T,
        "u" | "keyu" => KeyCode::KEY_U,
        "v" | "keyv" => KeyCode::KEY_V,
        "w" | "keyw" => KeyCode::KEY_W,
        "x" | "keyx" => KeyCode::KEY_X,
        "y" | "keyy" => KeyCode::KEY_Y,
        "z" | "keyz" => KeyCode::KEY_Z,
        "0" | "digit0" => KeyCode::KEY_0,
        "1" | "digit1" => KeyCode::KEY_1,
        "2" | "digit2" => KeyCode::KEY_2,
        "3" | "digit3" => KeyCode::KEY_3,
        "4" | "digit4" => KeyCode::KEY_4,
        "5" | "digit5" => KeyCode::KEY_5,
        "6" | "digit6" => KeyCode::KEY_6,
        "7" | "digit7" => KeyCode::KEY_7,
        "8" | "digit8" => KeyCode::KEY_8,
        "9" | "digit9" => KeyCode::KEY_9,
        "f1" => KeyCode::KEY_F1,
        "f2" => KeyCode::KEY_F2,
        "f3" => KeyCode::KEY_F3,
        "f4" => KeyCode::KEY_F4,
        "f5" => KeyCode::KEY_F5,
        "f6" => KeyCode::KEY_F6,
        "f7" => KeyCode::KEY_F7,
        "f8" => KeyCode::KEY_F8,
        "f9" => KeyCode::KEY_F9,
        "f10" => KeyCode::KEY_F10,
        "f11" => KeyCode::KEY_F11,
        "f12" => KeyCode::KEY_F12,
        "f13" => KeyCode::KEY_F13,
        "f14" => KeyCode::KEY_F14,
        "f15" => KeyCode::KEY_F15,
        "f16" => KeyCode::KEY_F16,
        "f17" => KeyCode::KEY_F17,
        "f18" => KeyCode::KEY_F18,
        "f19" => KeyCode::KEY_F19,
        "f20" => KeyCode::KEY_F20,
        "f21" => KeyCode::KEY_F21,
        "f22" => KeyCode::KEY_F22,
        "f23" => KeyCode::KEY_F23,
        "f24" => KeyCode::KEY_F24,
        "escape" | "esc" => KeyCode::KEY_ESC,
        "enter" | "return" => KeyCode::KEY_ENTER,
        "space" => KeyCode::KEY_SPACE,
        "tab" => KeyCode::KEY_TAB,
        "backspace" => KeyCode::KEY_BACKSPACE,
        "delete" => KeyCode::KEY_DELETE,
        "insert" => KeyCode::KEY_INSERT,
        "home" => KeyCode::KEY_HOME,
        "end" => KeyCode::KEY_END,
        "pageup" => KeyCode::KEY_PAGEUP,
        "pagedown" => KeyCode::KEY_PAGEDOWN,
        "left" | "arrowleft" => KeyCode::KEY_LEFT,
        "right" | "arrowright" => KeyCode::KEY_RIGHT,
        "up" | "arrowup" => KeyCode::KEY_UP,
        "down" | "arrowdown" => KeyCode::KEY_DOWN,
        "printscreen" | "print" | "prtsc" => KeyCode::KEY_SYSRQ,
        "minus" | "-" => KeyCode::KEY_MINUS,
        "equal" | "=" => KeyCode::KEY_EQUAL,
        "comma" | "," => KeyCode::KEY_COMMA,
        "period" | "." => KeyCode::KEY_DOT,
        "slash" | "/" => KeyCode::KEY_SLASH,
        "semicolon" | ";" => KeyCode::KEY_SEMICOLON,
        "quote" | "'" => KeyCode::KEY_APOSTROPHE,
        "bracketleft" | "[" => KeyCode::KEY_LEFTBRACE,
        "bracketright" | "]" => KeyCode::KEY_RIGHTBRACE,
        "backslash" | "\\" => KeyCode::KEY_BACKSLASH,
        "backquote" | "`" => KeyCode::KEY_GRAVE,
        _ => return None,
    };
    Some(code)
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

fn modifier_index(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::KEY_LEFTCTRL => Some(0),
        KeyCode::KEY_RIGHTCTRL => Some(1),
        KeyCode::KEY_LEFTALT => Some(2),
        KeyCode::KEY_RIGHTALT => Some(3),
        KeyCode::KEY_LEFTSHIFT => Some(4),
        KeyCode::KEY_RIGHTSHIFT => Some(5),
        KeyCode::KEY_LEFTMETA => Some(6),
        KeyCode::KEY_RIGHTMETA => Some(7),
        _ => None,
    }
}

/// Pure, testable state machine matching raw key press/release events against [`HotkeyConfig`].
#[derive(Clone, Debug)]
pub struct HotkeyMatcher {
    config: HotkeyConfig,
    held_mods: [bool; 8],
    hold_active: bool,
}

impl HotkeyMatcher {
    /// Creates a new matcher with no keys held.
    #[must_use]
    pub const fn new(config: HotkeyConfig) -> Self {
        Self {
            config,
            held_mods: [false; 8],
            hold_active: false,
        }
    }

    /// Replaces the active shortcut configuration, releasing any active hold session.
    pub fn set_config(&mut self, config: HotkeyConfig) -> Option<HotkeyEvent> {
        self.config = config;
        if self.hold_active {
            self.hold_active = false;
            Some(HotkeyEvent::PriceCheckHoldReleased)
        } else {
            None
        }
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

    /// Feeds one `EV_KEY` event (`value`: `0` = release, `1` = press, `2` = repeat).
    pub fn handle_key(&mut self, code: KeyCode, value: i32) -> Option<HotkeyEvent> {
        if value == 2 {
            return None;
        }
        let pressed = value == 1;
        let is_modifier = if let Some(idx) = modifier_index(code) {
            self.held_mods[idx] = pressed;
            true
        } else {
            false
        };

        if !pressed {
            if self.hold_active
                && let Some(binding) = self.config.price_check_hold
                && (code == binding.key || !self.modifiers_match(binding))
            {
                self.hold_active = false;
                return Some(HotkeyEvent::PriceCheckHoldReleased);
            }
            return None;
        }

        if is_modifier {
            return None;
        }

        if let Some(binding) = self.config.price_check_hold
            && code == binding.key
            && self.modifiers_match(binding)
        {
            self.hold_active = true;
            return Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: self.held_modifiers(),
            });
        }

        if let Some(binding) = self.config.price_check_locked
            && code == binding.key
            && self.modifiers_match(binding)
        {
            return Some(HotkeyEvent::PriceCheckLocked {
                held_modifiers: self.held_modifiers(),
            });
        }

        if let Some(binding) = self.config.open_settings
            && code == binding.key
            && self.modifiers_match(binding)
        {
            return Some(HotkeyEvent::OpenSettings);
        }

        if let Some(binding) = self.config.item_search
            && code == binding.key
            && self.modifiers_match(binding)
        {
            return Some(HotkeyEvent::ItemSearch);
        }

        for (binding, action) in &self.config.macros {
            if code == binding.key && self.modifiers_match(*binding) {
                return Some(match action {
                    MacroAction::ChatCommand(id) => HotkeyEvent::ChatCommand(id.clone()),
                    MacroAction::RegexHotkey(id) => HotkeyEvent::RegexHotkey(id.clone()),
                });
            }
        }

        None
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

fn is_keyboard_device(device: &Device) -> bool {
    let name = device.name().unwrap_or_default().to_ascii_lowercase();
    if name.contains(SELF_DEVICE_MARKER) {
        return false;
    }
    device
        .supported_keys()
        .is_some_and(|keys| keys.contains(KeyCode::KEY_A) && keys.contains(KeyCode::KEY_D))
}

/// Returns `true` if at least one non-self keyboard `/dev/input/event*` device is readable.
#[must_use]
pub fn check_evdev_keyboards_readable() -> bool {
    evdev::enumerate().any(|(_, dev)| is_keyboard_device(&dev))
}

/// Non-blocking passive reader over all readable keyboard `/dev/input/event*` nodes.
pub struct EvdevHotkeyListener {
    devices: Vec<(PathBuf, Device)>,
    matcher: HotkeyMatcher,
    last_rescan: Instant,
}

impl EvdevHotkeyListener {
    /// Opens all readable keyboard devices (excluding `bargain_poe2`'s own virtual keyboard).
    ///
    /// # Errors
    /// Returns [`PlatformError::UinputPermissionDenied`] when no readable keyboard device exists.
    pub fn open(config: HotkeyConfig) -> Result<Self, PlatformError> {
        let devices = enumerate_keyboards(&[]);
        if devices.is_empty() {
            return Err(PlatformError::UinputPermissionDenied);
        }
        Ok(Self {
            devices,
            matcher: HotkeyMatcher::new(config),
            last_rescan: Instant::now(),
        })
    }

    /// Number of currently monitored keyboard devices.
    #[must_use]
    pub fn device_count(&self) -> usize {
        self.devices.len()
    }

    /// Hot-reloads shortcut bindings without restarting the listener or grabbing devices.
    pub fn set_config(&mut self, config: HotkeyConfig) -> Option<HotkeyEvent> {
        self.matcher.set_config(config)
    }

    /// Drains all pending non-blocking key events and periodically rescans for new keyboards.
    pub fn poll_events(&mut self) -> Vec<HotkeyEvent> {
        if self.last_rescan.elapsed() >= RESCAN_INTERVAL {
            let existing: Vec<PathBuf> = self.devices.iter().map(|(p, _)| p.clone()).collect();
            let added = enumerate_keyboards(&existing);
            self.devices.extend(added);
            self.last_rescan = Instant::now();
        }

        let mut events = Vec::new();
        let mut disconnected = Vec::new();

        for (idx, (_, device)) in self.devices.iter_mut().enumerate() {
            match device.fetch_events() {
                Ok(iter) => {
                    for ev in iter {
                        if ev.event_type() == EventType::KEY
                            && let Some(hotkey_event) =
                                self.matcher.handle_key(KeyCode(ev.code()), ev.value())
                        {
                            events.push(hotkey_event);
                        }
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => {}
                Err(_) => disconnected.push(idx),
            }
        }

        for idx in disconnected.into_iter().rev() {
            self.devices.swap_remove(idx);
        }

        events
    }
}

fn enumerate_keyboards(skip_paths: &[PathBuf]) -> Vec<(PathBuf, Device)> {
    let mut found = Vec::new();
    for (path, dev) in evdev::enumerate() {
        if skip_paths.iter().any(|existing| existing == &path) {
            continue;
        }
        if !is_keyboard_device(&dev) {
            continue;
        }
        if dev.set_nonblocking(true).is_ok() {
            found.push((path, dev));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_canonical_and_aliased_hotkey_specs() {
        let hold = parse_hotkey_spec("ctrl+d").unwrap();
        assert!(hold.ctrl && !hold.alt && !hold.shift && !hold.super_key);
        assert_eq!(hold.key, KeyCode::KEY_D);

        let locked = parse_hotkey_spec("Control+Option+KeyD").unwrap();
        assert!(locked.ctrl && locked.alt && !locked.shift && !locked.super_key);
        assert_eq!(locked.key, KeyCode::KEY_D);

        let settings = parse_hotkey_spec("LOGO+Shift+F12").unwrap();
        assert!(!settings.ctrl && !settings.alt && settings.shift && settings.super_key);
        assert_eq!(settings.key, KeyCode::KEY_F12);

        let print = parse_hotkey_spec("ctrl+printscreen").unwrap();
        assert!(print.ctrl && print.key == KeyCode::KEY_SYSRQ);

        assert_eq!(parse_hotkey_spec(""), None);
        assert_eq!(parse_hotkey_spec("ctrl+alt"), None);
        assert_eq!(parse_hotkey_spec("ctrl+a+b"), None);
        assert_eq!(parse_hotkey_spec("ctrl+nonexistent"), None);
    }

    #[test]
    fn matcher_distinguishes_exact_modifiers_and_ignores_repeats() {
        let settings = AppSettings::default();
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&settings));

        // Pressing Ctrl+Alt+D triggers Locked, never Hold.
        assert_eq!(matcher.handle_key(KeyCode::KEY_LEFTCTRL, 1), None);
        assert_eq!(matcher.handle_key(KeyCode::KEY_LEFTALT, 1), None);
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckLocked {
                held_modifiers: vec![ModifierKey::LeftCtrl, ModifierKey::LeftAlt],
            })
        );
        // Key repeat ignored.
        assert_eq!(matcher.handle_key(KeyCode::KEY_D, 2), None);
        assert_eq!(matcher.handle_key(KeyCode::KEY_D, 0), None);
        assert_eq!(matcher.handle_key(KeyCode::KEY_LEFTALT, 0), None);

        // Now Ctrl+D triggers Hold; releasing D emits one HoldReleased.
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: vec![ModifierKey::LeftCtrl],
            })
        );
        assert_eq!(matcher.handle_key(KeyCode::KEY_D, 2), None);
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_D, 0),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        // Releasing Ctrl afterward does not emit a duplicate release.
        assert_eq!(matcher.handle_key(KeyCode::KEY_LEFTCTRL, 0), None);
    }

    #[test]
    fn matcher_releases_hold_on_modifier_release_or_config_reload() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));

        matcher.handle_key(KeyCode::KEY_RIGHTCTRL, 1);
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: vec![ModifierKey::RightCtrl],
            })
        );
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_RIGHTCTRL, 0),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        assert_eq!(matcher.handle_key(KeyCode::KEY_D, 0), None);

        // Rebinding mid-hold cleanly releases active hold.
        matcher.handle_key(KeyCode::KEY_LEFTCTRL, 1);
        assert!(matches!(
            matcher.handle_key(KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckHoldPressed { .. })
        ));
        assert_eq!(
            matcher.set_config(HotkeyConfig::default()),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        assert_eq!(matcher.handle_key(KeyCode::KEY_D, 0), None);
    }

    #[test]
    fn matcher_emits_open_settings_on_ctrl_alt_s() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));
        matcher.handle_key(KeyCode::KEY_LEFTCTRL, 1);
        matcher.handle_key(KeyCode::KEY_LEFTALT, 1);
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_S, 1),
            Some(HotkeyEvent::OpenSettings)
        );
    }

    #[test]
    fn matcher_emits_item_search_on_ctrl_space() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));
        matcher.handle_key(KeyCode::KEY_LEFTCTRL, 1);
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_SPACE, 1),
            Some(HotkeyEvent::ItemSearch)
        );
    }

    #[test]
    fn matcher_emits_chat_command_and_regex_hotkeys() {
        let mut settings = AppSettings::default();
        settings.regex_hotkeys.push(crate::settings::RegexHotkey {
            id: "maps".into(),
            label: "Maps".into(),
            pattern: "!reflect".into(),
            hotkey: Some("alt+r".into()),
            paste: false,
        });
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&settings));
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_F5, 1),
            Some(HotkeyEvent::ChatCommand("hideout".into()))
        );
        assert_eq!(matcher.handle_key(KeyCode::KEY_F5, 0), None);
        matcher.handle_key(KeyCode::KEY_LEFTALT, 1);
        assert_eq!(
            matcher.handle_key(KeyCode::KEY_R, 1),
            Some(HotkeyEvent::RegexHotkey("maps".into()))
        );
    }
}
