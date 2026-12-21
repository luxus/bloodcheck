//! Virtual keyboard `Ctrl+C` injection via `/dev/uinput` with modifier hygiene.

use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::thread;
use std::time::Duration;

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode};

use crate::error::PlatformError;

const UINPUT_PATH: &str = "/dev/uinput";

/// Physical modifier keys that must be released before injecting `Ctrl+C`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModifierKey {
    LeftCtrl,
    RightCtrl,
    LeftShift,
    RightShift,
    LeftAlt,
    RightAlt,
    LeftMeta,
    RightMeta,
}

/// Keys emitted in a synthetic copy/paste/chat sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputKey {
    Modifier(ModifierKey),
    C,
    V,
    Enter,
}

/// Single key press or release step in a synthetic sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyAction {
    pub key: InputKey,
    pub pressed: bool,
}

/// Configurable press/release timings (in milliseconds) for `/dev/uinput`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyTiming {
    pub pre_release_ms: u64,
    pub modifier_settle_ms: u64,
    pub key_hold_ms: u64,
    pub post_key_ms: u64,
    pub post_release_ms: u64,
}

impl Default for CopyTiming {
    fn default() -> Self {
        Self {
            pre_release_ms: 15,
            modifier_settle_ms: 12,
            key_hold_ms: 20,
            post_key_ms: 6,
            post_release_ms: 15,
        }
    }
}

/// Picks a `Control` keycode that avoids colliding with the user's held `Ctrl`.
///
/// Prefers `RightCtrl` (distinct from `LeftCtrl` so a racing physical/remote
/// `LeftCtrl` release cannot cancel the synthetic copy chord into a bare `C`).
/// Always leaves `Alt` on `LeftAlt` because `RightAlt` is `AltGr` on EU layouts.
#[must_use]
pub fn choose_copy_ctrl_key(held_modifiers: &[ModifierKey]) -> ModifierKey {
    if held_modifiers.contains(&ModifierKey::RightCtrl)
        && !held_modifiers.contains(&ModifierKey::LeftCtrl)
    {
        ModifierKey::LeftCtrl
    } else {
        ModifierKey::RightCtrl
    }
}

/// Builds a modifier-clean copy sequence that releases any held modifiers,
/// sends `Ctrl+C` using a non-colliding `Ctrl` key, and optionally restores modifiers.
#[must_use]
pub fn build_copy_sequence(
    held_modifiers: &[ModifierKey],
    restore_modifiers: bool,
) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let mut actions = Vec::with_capacity(held_modifiers.len() * 2 + 4);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if restore_modifiers {
        for &modifier in held_modifiers {
            actions.push(KeyAction {
                key: InputKey::Modifier(modifier),
                pressed: true,
            });
        }
    }
    actions
}

/// Builds a modifier-clean `Ctrl+Alt+C` sequence so PoE 2 copies advanced mod roll ranges.
#[must_use]
pub fn build_advanced_copy_sequence(
    held_modifiers: &[ModifierKey],
    restore_modifiers: bool,
) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let mut actions = Vec::with_capacity(held_modifiers.len() * 2 + 6);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ModifierKey::LeftAlt),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ModifierKey::LeftAlt),
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if restore_modifiers {
        for &modifier in held_modifiers {
            actions.push(KeyAction {
                key: InputKey::Modifier(modifier),
                pressed: true,
            });
        }
    }
    actions
}

/// Builds a modifier-clean `Ctrl+V` sequence for pasting regex or chat text.
#[must_use]
pub fn build_paste_sequence(
    held_modifiers: &[ModifierKey],
    restore_modifiers: bool,
) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let mut actions = Vec::with_capacity(held_modifiers.len() * 2 + 4);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if restore_modifiers {
        for &modifier in held_modifiers {
            actions.push(KeyAction {
                key: InputKey::Modifier(modifier),
                pressed: true,
            });
        }
    }
    actions
}

/// Builds a modifier-clean chat macro sequence: `Enter`, `Ctrl+V`, and optionally `Enter`.
#[must_use]
pub fn build_chat_sequence(held_modifiers: &[ModifierKey], submit: bool) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let extra = if submit { 2 } else { 0 };
    let mut actions = Vec::with_capacity(held_modifiers.len() + 6 + extra);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Enter,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::Enter,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if submit {
        actions.push(KeyAction {
            key: InputKey::Enter,
            pressed: true,
        });
        actions.push(KeyAction {
            key: InputKey::Enter,
            pressed: false,
        });
    }
    actions
}

/// Checks whether the current process can open `/dev/uinput` for writing.
///
/// # Errors
/// Returns [`PlatformError::UinputPermissionDenied`] on `EACCES`/`EPERM`, or
/// [`PlatformError::UinputIo`] on other errors (such as missing kernel module).
pub fn check_uinput_writable() -> Result<(), PlatformError> {
    OpenOptions::new()
        .write(true)
        .open(UINPUT_PATH)
        .map(|_| ())
        .map_err(|err| {
            if err.kind() == ErrorKind::PermissionDenied {
                PlatformError::UinputPermissionDenied
            } else {
                PlatformError::UinputIo(format!("open {UINPUT_PATH}: {err}"))
            }
        })
}

/// Persistent `/dev/uinput` virtual keyboard for sending `Ctrl+C` into the focused game window.
pub struct UinputInjector {
    device: VirtualDevice,
}

impl UinputInjector {
    /// Creates a new virtual keyboard registered with the Linux input subsystem.
    ///
    /// # Errors
    /// Returns [`PlatformError::UinputPermissionDenied`] if `/dev/uinput` is not
    /// writable, or [`PlatformError::UinputIo`] if device creation fails.
    pub fn new() -> Result<Self, PlatformError> {
        check_uinput_writable()?;

        let mut keys = AttributeSet::<KeyCode>::new();
        for key in [
            KeyCode::KEY_LEFTCTRL,
            KeyCode::KEY_RIGHTCTRL,
            KeyCode::KEY_LEFTSHIFT,
            KeyCode::KEY_RIGHTSHIFT,
            KeyCode::KEY_LEFTALT,
            KeyCode::KEY_RIGHTALT,
            KeyCode::KEY_LEFTMETA,
            KeyCode::KEY_RIGHTMETA,
            KeyCode::KEY_C,
            KeyCode::KEY_V,
            KeyCode::KEY_ENTER,
        ] {
            keys.insert(key);
        }

        let device = VirtualDevice::builder()
            .map_err(|err| map_uinput_err("builder", &err))?
            .name("bargain_poe2 virtual keyboard")
            .with_keys(&keys)
            .map_err(|err| map_uinput_err("with_keys", &err))?
            .build()
            .map_err(|err| map_uinput_err("build", &err))?;

        Ok(Self { device })
    }

    /// Emits a modifier-clean `Ctrl+C` using the supplied press/release timings.
    ///
    /// # Errors
    /// Returns [`PlatformError::UinputIo`] if writing events to `/dev/uinput` fails.
    pub fn send_copy(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        let ctrl_key = choose_copy_ctrl_key(held_modifiers);
        let actions = build_copy_sequence(held_modifiers, restore_modifiers);
        self.emit_copy_actions(&actions, held_modifiers.len(), ctrl_key, timing)
    }

    /// Emits a modifier-clean `Ctrl+Alt+C` so PoE 2 includes advanced `(min-max)` roll ranges.
    ///
    /// # Errors
    /// Returns [`PlatformError::UinputIo`] if writing events to `/dev/uinput` fails.
    pub fn send_advanced_copy(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        let ctrl_key = choose_copy_ctrl_key(held_modifiers);
        let actions = build_advanced_copy_sequence(held_modifiers, restore_modifiers);
        self.emit_copy_actions(&actions, held_modifiers.len(), ctrl_key, timing)
    }

    /// Emits a modifier-clean `Ctrl+V` into the currently focused window.
    ///
    /// # Errors
    /// Returns [`PlatformError::UinputIo`] if writing events to `/dev/uinput` fails.
    pub fn send_paste(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        let ctrl_key = choose_copy_ctrl_key(held_modifiers);
        let actions = build_paste_sequence(held_modifiers, false);
        self.emit_copy_actions(&actions, held_modifiers.len(), ctrl_key, timing)
    }

    /// Emits `Enter`, `Ctrl+V`, and optionally `Enter` to paste and submit a PoE 2 chat command.
    ///
    /// # Errors
    /// Returns [`PlatformError::UinputIo`] if writing events to `/dev/uinput` fails.
    pub fn send_chat_command(
        &mut self,
        held_modifiers: &[ModifierKey],
        submit: bool,
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        let ctrl_key = choose_copy_ctrl_key(held_modifiers);
        let actions = build_chat_sequence(held_modifiers, submit);
        self.emit_copy_actions(&actions, held_modifiers.len(), ctrl_key, timing)
    }

    fn emit_copy_actions(
        &mut self,
        actions: &[KeyAction],
        release_count: usize,
        ctrl_key: ModifierKey,
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        for (idx, action) in actions.iter().enumerate() {
            let is_primary = matches!(action.key, InputKey::C | InputKey::V | InputKey::Enter);
            if matches!(action.key, InputKey::C | InputKey::V)
                && action.pressed
                && timing.modifier_settle_ms > 0
            {
                thread::sleep(Duration::from_millis(timing.modifier_settle_ms));
            }
            let code = input_key_to_code(action.key);
            let value = i32::from(action.pressed);
            let event = InputEvent::new(EventType::KEY.0, code.0, value);
            self.device
                .emit(&[event])
                .map_err(|err| map_uinput_err("emit", &err))?;

            if idx + 1 == release_count && timing.pre_release_ms > 0 {
                thread::sleep(Duration::from_millis(timing.pre_release_ms));
            } else if is_primary && action.pressed && timing.key_hold_ms > 0 {
                thread::sleep(Duration::from_millis(timing.key_hold_ms));
            } else if is_primary && !action.pressed && timing.post_key_ms > 0 {
                thread::sleep(Duration::from_millis(timing.post_key_ms));
            } else if action.key == InputKey::Modifier(ctrl_key)
                && !action.pressed
                && idx >= release_count
                && timing.post_release_ms > 0
            {
                thread::sleep(Duration::from_millis(timing.post_release_ms));
            }
        }

        Ok(())
    }
}

impl crate::traits::InputInjector for UinputInjector {
    type Modifier = ModifierKey;
    type Timing = CopyTiming;

    fn send_copy(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        Self::send_copy(self, held_modifiers, timing, restore_modifiers)
    }

    fn send_advanced_copy(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        Self::send_advanced_copy(self, held_modifiers, timing, restore_modifiers)
    }

    fn send_paste(
        &mut self,
        held_modifiers: &[ModifierKey],
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        Self::send_paste(self, held_modifiers, timing)
    }

    fn send_chat_command(
        &mut self,
        held_modifiers: &[ModifierKey],
        submit: bool,
        timing: CopyTiming,
    ) -> Result<(), PlatformError> {
        Self::send_chat_command(self, held_modifiers, submit, timing)
    }
}

fn input_key_to_code(key: InputKey) -> KeyCode {
    match key {
        InputKey::Modifier(ModifierKey::LeftCtrl) => KeyCode::KEY_LEFTCTRL,
        InputKey::Modifier(ModifierKey::RightCtrl) => KeyCode::KEY_RIGHTCTRL,
        InputKey::Modifier(ModifierKey::LeftShift) => KeyCode::KEY_LEFTSHIFT,
        InputKey::Modifier(ModifierKey::RightShift) => KeyCode::KEY_RIGHTSHIFT,
        InputKey::Modifier(ModifierKey::LeftAlt) => KeyCode::KEY_LEFTALT,
        InputKey::Modifier(ModifierKey::RightAlt) => KeyCode::KEY_RIGHTALT,
        InputKey::Modifier(ModifierKey::LeftMeta) => KeyCode::KEY_LEFTMETA,
        InputKey::Modifier(ModifierKey::RightMeta) => KeyCode::KEY_RIGHTMETA,
        InputKey::C => KeyCode::KEY_C,
        InputKey::V => KeyCode::KEY_V,
        InputKey::Enter => KeyCode::KEY_ENTER,
    }
}

fn map_uinput_err(step: &str, err: &std::io::Error) -> PlatformError {
    if err.kind() == ErrorKind::PermissionDenied {
        PlatformError::UinputPermissionDenied
    } else {
        PlatformError::UinputIo(format!("{step}: {err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_sequence_releases_modifiers_before_ctrl_c_and_balances_c() {
        let held = [ModifierKey::LeftShift, ModifierKey::LeftAlt];
        let seq = build_copy_sequence(&held, true);

        let c_press_idx = seq
            .iter()
            .position(|a| a.key == InputKey::C && a.pressed)
            .unwrap();
        let before_c = &seq[..c_press_idx];
        assert!(before_c.contains(&KeyAction {
            key: InputKey::Modifier(ModifierKey::LeftShift),
            pressed: false
        }));
        assert!(before_c.contains(&KeyAction {
            key: InputKey::Modifier(ModifierKey::LeftAlt),
            pressed: false
        }));
        assert!(before_c.contains(&KeyAction {
            key: InputKey::Modifier(ModifierKey::RightCtrl),
            pressed: true
        }));

        let ctrl_presses = seq
            .iter()
            .filter(|a| a.key == InputKey::Modifier(ModifierKey::RightCtrl) && a.pressed)
            .count();
        let ctrl_releases = seq
            .iter()
            .filter(|a| a.key == InputKey::Modifier(ModifierKey::RightCtrl) && !a.pressed)
            .count();
        let c_presses = seq
            .iter()
            .filter(|a| a.key == InputKey::C && a.pressed)
            .count();
        let c_releases = seq
            .iter()
            .filter(|a| a.key == InputKey::C && !a.pressed)
            .count();
        assert_eq!(ctrl_presses, ctrl_releases);
        assert_eq!(c_presses, 1);
        assert_eq!(c_releases, 1);
        assert_eq!(seq.len(), held.len() * 2 + 4);
    }

    #[test]
    fn copy_sequence_without_restore_omits_trailing_presses() {
        let seq = build_copy_sequence(&[ModifierKey::LeftAlt], false);
        assert_eq!(seq.len(), 5);
        assert_eq!(
            seq.last(),
            Some(&KeyAction {
                key: InputKey::Modifier(ModifierKey::RightCtrl),
                pressed: false,
            })
        );
    }

    #[test]
    fn choose_copy_ctrl_key_avoids_colliding_with_held_ctrl() {
        assert_eq!(choose_copy_ctrl_key(&[]), ModifierKey::RightCtrl);
        assert_eq!(
            choose_copy_ctrl_key(&[ModifierKey::LeftCtrl]),
            ModifierKey::RightCtrl
        );
        assert_eq!(
            choose_copy_ctrl_key(&[ModifierKey::RightCtrl]),
            ModifierKey::LeftCtrl
        );
        assert_eq!(
            choose_copy_ctrl_key(&[ModifierKey::LeftCtrl, ModifierKey::RightCtrl]),
            ModifierKey::RightCtrl
        );
    }

    #[test]
    fn advanced_copy_sequence_wraps_c_with_ctrl_and_alt() {
        let seq = build_advanced_copy_sequence(&[ModifierKey::LeftShift], false);
        assert_eq!(
            seq,
            vec![
                KeyAction {
                    key: InputKey::Modifier(ModifierKey::LeftShift),
                    pressed: false,
                },
                KeyAction {
                    key: InputKey::Modifier(ModifierKey::RightCtrl),
                    pressed: true,
                },
                KeyAction {
                    key: InputKey::Modifier(ModifierKey::LeftAlt),
                    pressed: true,
                },
                KeyAction {
                    key: InputKey::C,
                    pressed: true,
                },
                KeyAction {
                    key: InputKey::C,
                    pressed: false,
                },
                KeyAction {
                    key: InputKey::Modifier(ModifierKey::LeftAlt),
                    pressed: false,
                },
                KeyAction {
                    key: InputKey::Modifier(ModifierKey::RightCtrl),
                    pressed: false,
                },
            ]
        );
    }

    #[test]
    fn paste_and_chat_sequences_emit_expected_keys() {
        let paste = build_paste_sequence(&[ModifierKey::LeftAlt], false);
        assert_eq!(paste.len(), 5);
        assert!(paste.contains(&KeyAction {
            key: InputKey::V,
            pressed: true,
        }));

        let chat_submit = build_chat_sequence(&[ModifierKey::LeftCtrl], true);
        assert_eq!(
            chat_submit
                .iter()
                .filter(|a| a.key == InputKey::Enter && a.pressed)
                .count(),
            2
        );
        assert_eq!(
            chat_submit
                .iter()
                .filter(|a| a.key == InputKey::V && a.pressed)
                .count(),
            1
        );

        let chat_no_submit = build_chat_sequence(&[], false);
        assert_eq!(
            chat_no_submit
                .iter()
                .filter(|a| a.key == InputKey::Enter && a.pressed)
                .count(),
            1
        );
    }
}
