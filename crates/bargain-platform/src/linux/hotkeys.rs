//! Passive cross-compositor global hotkey listener backed by Linux `evdev`.

use std::io::ErrorKind;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use evdev::{Device, EventType, KeyCode};

use crate::error::PlatformError;
pub use crate::hotkey_types::{
    HotkeyBinding, HotkeyConfig, HotkeyEvent, HotkeyInput, HotkeyKey, HotkeyMatcher, MacroAction,
    parse_hotkey_spec, parse_key_name,
};
use crate::input_types::ModifierKey;

const RESCAN_INTERVAL: Duration = Duration::from_secs(5);
const SELF_DEVICE_MARKER: &str = "bargain_poe2";

/// Maps an `evdev::KeyCode` into a platform-neutral [`HotkeyInput`].
#[allow(
    clippy::too_many_lines,
    reason = "complete 1:1 evdev KeyCode to HotkeyInput mapping"
)]
#[must_use]
pub fn evdev_to_hotkey_input(code: KeyCode) -> Option<HotkeyInput> {
    let modifier = match code {
        KeyCode::KEY_LEFTCTRL => Some(ModifierKey::LeftCtrl),
        KeyCode::KEY_RIGHTCTRL => Some(ModifierKey::RightCtrl),
        KeyCode::KEY_LEFTALT => Some(ModifierKey::LeftAlt),
        KeyCode::KEY_RIGHTALT => Some(ModifierKey::RightAlt),
        KeyCode::KEY_LEFTSHIFT => Some(ModifierKey::LeftShift),
        KeyCode::KEY_RIGHTSHIFT => Some(ModifierKey::RightShift),
        KeyCode::KEY_LEFTMETA => Some(ModifierKey::LeftMeta),
        KeyCode::KEY_RIGHTMETA => Some(ModifierKey::RightMeta),
        _ => None,
    };
    if let Some(m) = modifier {
        return Some(HotkeyInput::Modifier(m));
    }

    let key = match code {
        KeyCode::KEY_A => HotkeyKey::A,
        KeyCode::KEY_B => HotkeyKey::B,
        KeyCode::KEY_C => HotkeyKey::C,
        KeyCode::KEY_D => HotkeyKey::D,
        KeyCode::KEY_E => HotkeyKey::E,
        KeyCode::KEY_F => HotkeyKey::F,
        KeyCode::KEY_G => HotkeyKey::G,
        KeyCode::KEY_H => HotkeyKey::H,
        KeyCode::KEY_I => HotkeyKey::I,
        KeyCode::KEY_J => HotkeyKey::J,
        KeyCode::KEY_K => HotkeyKey::K,
        KeyCode::KEY_L => HotkeyKey::L,
        KeyCode::KEY_M => HotkeyKey::M,
        KeyCode::KEY_N => HotkeyKey::N,
        KeyCode::KEY_O => HotkeyKey::O,
        KeyCode::KEY_P => HotkeyKey::P,
        KeyCode::KEY_Q => HotkeyKey::Q,
        KeyCode::KEY_R => HotkeyKey::R,
        KeyCode::KEY_S => HotkeyKey::S,
        KeyCode::KEY_T => HotkeyKey::T,
        KeyCode::KEY_U => HotkeyKey::U,
        KeyCode::KEY_V => HotkeyKey::V,
        KeyCode::KEY_W => HotkeyKey::W,
        KeyCode::KEY_X => HotkeyKey::X,
        KeyCode::KEY_Y => HotkeyKey::Y,
        KeyCode::KEY_Z => HotkeyKey::Z,
        KeyCode::KEY_0 => HotkeyKey::Digit0,
        KeyCode::KEY_1 => HotkeyKey::Digit1,
        KeyCode::KEY_2 => HotkeyKey::Digit2,
        KeyCode::KEY_3 => HotkeyKey::Digit3,
        KeyCode::KEY_4 => HotkeyKey::Digit4,
        KeyCode::KEY_5 => HotkeyKey::Digit5,
        KeyCode::KEY_6 => HotkeyKey::Digit6,
        KeyCode::KEY_7 => HotkeyKey::Digit7,
        KeyCode::KEY_8 => HotkeyKey::Digit8,
        KeyCode::KEY_9 => HotkeyKey::Digit9,
        KeyCode::KEY_F1 => HotkeyKey::F1,
        KeyCode::KEY_F2 => HotkeyKey::F2,
        KeyCode::KEY_F3 => HotkeyKey::F3,
        KeyCode::KEY_F4 => HotkeyKey::F4,
        KeyCode::KEY_F5 => HotkeyKey::F5,
        KeyCode::KEY_F6 => HotkeyKey::F6,
        KeyCode::KEY_F7 => HotkeyKey::F7,
        KeyCode::KEY_F8 => HotkeyKey::F8,
        KeyCode::KEY_F9 => HotkeyKey::F9,
        KeyCode::KEY_F10 => HotkeyKey::F10,
        KeyCode::KEY_F11 => HotkeyKey::F11,
        KeyCode::KEY_F12 => HotkeyKey::F12,
        KeyCode::KEY_F13 => HotkeyKey::F13,
        KeyCode::KEY_F14 => HotkeyKey::F14,
        KeyCode::KEY_F15 => HotkeyKey::F15,
        KeyCode::KEY_F16 => HotkeyKey::F16,
        KeyCode::KEY_F17 => HotkeyKey::F17,
        KeyCode::KEY_F18 => HotkeyKey::F18,
        KeyCode::KEY_F19 => HotkeyKey::F19,
        KeyCode::KEY_F20 => HotkeyKey::F20,
        KeyCode::KEY_F21 => HotkeyKey::F21,
        KeyCode::KEY_F22 => HotkeyKey::F22,
        KeyCode::KEY_F23 => HotkeyKey::F23,
        KeyCode::KEY_F24 => HotkeyKey::F24,
        KeyCode::KEY_ESC => HotkeyKey::Escape,
        KeyCode::KEY_ENTER => HotkeyKey::Enter,
        KeyCode::KEY_SPACE => HotkeyKey::Space,
        KeyCode::KEY_TAB => HotkeyKey::Tab,
        KeyCode::KEY_BACKSPACE => HotkeyKey::Backspace,
        KeyCode::KEY_DELETE => HotkeyKey::Delete,
        KeyCode::KEY_INSERT => HotkeyKey::Insert,
        KeyCode::KEY_HOME => HotkeyKey::Home,
        KeyCode::KEY_END => HotkeyKey::End,
        KeyCode::KEY_PAGEUP => HotkeyKey::PageUp,
        KeyCode::KEY_PAGEDOWN => HotkeyKey::PageDown,
        KeyCode::KEY_LEFT => HotkeyKey::Left,
        KeyCode::KEY_RIGHT => HotkeyKey::Right,
        KeyCode::KEY_UP => HotkeyKey::Up,
        KeyCode::KEY_DOWN => HotkeyKey::Down,
        KeyCode::KEY_SYSRQ => HotkeyKey::PrintScreen,
        KeyCode::KEY_MINUS => HotkeyKey::Minus,
        KeyCode::KEY_EQUAL => HotkeyKey::Equal,
        KeyCode::KEY_COMMA => HotkeyKey::Comma,
        KeyCode::KEY_DOT => HotkeyKey::Period,
        KeyCode::KEY_SLASH => HotkeyKey::Slash,
        KeyCode::KEY_SEMICOLON => HotkeyKey::Semicolon,
        KeyCode::KEY_APOSTROPHE => HotkeyKey::Apostrophe,
        KeyCode::KEY_LEFTBRACE => HotkeyKey::LeftBracket,
        KeyCode::KEY_RIGHTBRACE => HotkeyKey::RightBracket,
        KeyCode::KEY_BACKSLASH => HotkeyKey::Backslash,
        KeyCode::KEY_GRAVE => HotkeyKey::Grave,
        _ => return None,
    };
    Some(HotkeyInput::Key(key))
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
                            && ev.value() != 2
                            && let Some(input) = evdev_to_hotkey_input(KeyCode(ev.code()))
                            && let Some(hotkey_event) =
                                self.matcher.handle_input(input, ev.value() == 1)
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
    use crate::settings::AppSettings;

    fn feed(matcher: &mut HotkeyMatcher, code: KeyCode, value: i32) -> Option<HotkeyEvent> {
        if value == 2 {
            return None;
        }
        matcher.handle_input(evdev_to_hotkey_input(code)?, value == 1)
    }

    #[test]
    fn parses_canonical_and_aliased_hotkey_specs() {
        let hold = parse_hotkey_spec("ctrl+d").unwrap();
        assert!(hold.ctrl && !hold.alt && !hold.shift && !hold.super_key);
        assert_eq!(hold.key, HotkeyKey::D);

        let locked = parse_hotkey_spec("Control+Option+KeyD").unwrap();
        assert!(locked.ctrl && locked.alt && !locked.shift && !locked.super_key);
        assert_eq!(locked.key, HotkeyKey::D);

        let settings = parse_hotkey_spec("LOGO+Shift+F12").unwrap();
        assert!(!settings.ctrl && !settings.alt && settings.shift && settings.super_key);
        assert_eq!(settings.key, HotkeyKey::F12);

        let print = parse_hotkey_spec("ctrl+printscreen").unwrap();
        assert!(print.ctrl && print.key == HotkeyKey::PrintScreen);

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
        assert_eq!(feed(&mut matcher, KeyCode::KEY_LEFTCTRL, 1), None);
        assert_eq!(feed(&mut matcher, KeyCode::KEY_LEFTALT, 1), None);
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckLocked {
                held_modifiers: vec![ModifierKey::LeftCtrl, ModifierKey::LeftAlt],
            })
        );
        // Key repeat ignored.
        assert_eq!(feed(&mut matcher, KeyCode::KEY_D, 2), None);
        assert_eq!(feed(&mut matcher, KeyCode::KEY_D, 0), None);
        assert_eq!(feed(&mut matcher, KeyCode::KEY_LEFTALT, 0), None);

        // Now Ctrl+D triggers Hold; releasing D emits one HoldReleased.
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: vec![ModifierKey::LeftCtrl],
            })
        );
        assert_eq!(feed(&mut matcher, KeyCode::KEY_D, 2), None);
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_D, 0),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        // Releasing Ctrl afterward does not emit a duplicate release.
        assert_eq!(feed(&mut matcher, KeyCode::KEY_LEFTCTRL, 0), None);
    }

    #[test]
    fn matcher_releases_hold_on_modifier_release_or_config_reload() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));

        feed(&mut matcher, KeyCode::KEY_RIGHTCTRL, 1);
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: vec![ModifierKey::RightCtrl],
            })
        );
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_RIGHTCTRL, 0),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        assert_eq!(feed(&mut matcher, KeyCode::KEY_D, 0), None);

        // Rebinding mid-hold cleanly releases active hold.
        feed(&mut matcher, KeyCode::KEY_LEFTCTRL, 1);
        assert!(matches!(
            feed(&mut matcher, KeyCode::KEY_D, 1),
            Some(HotkeyEvent::PriceCheckHoldPressed { .. })
        ));
        assert_eq!(
            matcher.set_config(HotkeyConfig::default()),
            Some(HotkeyEvent::PriceCheckHoldReleased)
        );
        assert_eq!(feed(&mut matcher, KeyCode::KEY_D, 0), None);
    }

    #[test]
    fn matcher_emits_open_settings_on_ctrl_alt_s() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));
        feed(&mut matcher, KeyCode::KEY_LEFTCTRL, 1);
        feed(&mut matcher, KeyCode::KEY_LEFTALT, 1);
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_S, 1),
            Some(HotkeyEvent::OpenSettings)
        );
    }

    #[test]
    fn matcher_emits_item_search_on_ctrl_space() {
        let mut matcher = HotkeyMatcher::new(HotkeyConfig::from_settings(&AppSettings::default()));
        feed(&mut matcher, KeyCode::KEY_LEFTCTRL, 1);
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_SPACE, 1),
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
            feed(&mut matcher, KeyCode::KEY_F5, 1),
            Some(HotkeyEvent::ChatCommand("hideout".into()))
        );
        assert_eq!(feed(&mut matcher, KeyCode::KEY_F5, 0), None);
        feed(&mut matcher, KeyCode::KEY_LEFTALT, 1);
        assert_eq!(
            feed(&mut matcher, KeyCode::KEY_R, 1),
            Some(HotkeyEvent::RegexHotkey("maps".into()))
        );
    }
}
