//! Win32 `SendInput` keyboard chord injector implementing [`InputInjector`].

use std::mem::size_of;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RETURN, VK_RMENU, VK_RSHIFT, VK_RWIN,
};

use crate::error::PlatformError;
use crate::input_types::{
    CopyTiming, InputKey, KeyAction, ModifierKey, build_advanced_copy_sequence,
    build_chat_sequence, build_copy_sequence, build_paste_sequence,
};
use crate::traits::InputInjector;

const VK_C: VIRTUAL_KEY = 0x43;
const VK_V: VIRTUAL_KEY = 0x56;

/// Win32 synthetic keyboard injector backed by `SendInput`.
#[derive(Default)]
pub struct WindowsInputInjector;

impl WindowsInputInjector {
    /// Creates a new `SendInput` injector.
    ///
    /// # Errors
    /// Infallible on Windows; returns `Result` to match Linux `UinputInjector::new()`.
    pub const fn new() -> Result<Self, PlatformError> {
        Ok(Self)
    }

    fn effective_held_modifiers(held: &[ModifierKey]) -> Vec<ModifierKey> {
        if !held.is_empty() {
            return held.to_vec();
        }
        let mut detected = Vec::new();
        for modifier in [
            ModifierKey::LeftCtrl,
            ModifierKey::RightCtrl,
            ModifierKey::LeftAlt,
            ModifierKey::RightAlt,
            ModifierKey::LeftShift,
            ModifierKey::RightShift,
            ModifierKey::LeftMeta,
            ModifierKey::RightMeta,
        ] {
            let (vk, _) = map_modifier(modifier);
            // SAFETY: `GetAsyncKeyState` takes a virtual key code and has no pointer preconditions.
            let state = unsafe { GetAsyncKeyState(i32::from(vk)) };
            if state < 0 {
                detected.push(modifier);
            }
        }
        detected
    }

    fn send_action(action: KeyAction) -> Result<(), PlatformError> {
        let (vk, extended) = map_key(action.key);
        let mut flags: KEYBD_EVENT_FLAGS = 0;
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if !action.pressed {
            flags |= KEYEVENTF_KEYUP;
        }
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let cb_size = i32::try_from(size_of::<INPUT>()).unwrap_or(40);
        // SAFETY: `input` is a valid initialized stack `INPUT` matching `cb_size`.
        let sent = unsafe { SendInput(1, &raw const input, cb_size) };
        if sent == 0 {
            return Err(PlatformError::WindowsApi(
                "SendInput returned 0 (target window may be running as Administrator)".into(),
            ));
        }
        Ok(())
    }

    fn emit_sequence(actions: &[KeyAction], timing: CopyTiming) -> Result<(), PlatformError> {
        let mut saw_non_modifier = false;
        for (idx, &action) in actions.iter().enumerate() {
            Self::send_action(action)?;
            let is_mod = matches!(action.key, InputKey::Modifier(_));
            if !is_mod && action.pressed {
                saw_non_modifier = true;
                sleep_ms(timing.key_hold_ms);
            } else if !is_mod && !action.pressed {
                sleep_ms(timing.post_key_ms);
            } else if !saw_non_modifier && !action.pressed {
                let next_is_press = actions.get(idx + 1).is_some_and(|next| next.pressed);
                if next_is_press {
                    sleep_ms(timing.pre_release_ms);
                }
            } else if !saw_non_modifier && action.pressed {
                let next_is_non_mod = actions
                    .get(idx + 1)
                    .is_some_and(|next| !matches!(next.key, InputKey::Modifier(_)));
                if next_is_non_mod {
                    sleep_ms(timing.modifier_settle_ms);
                }
            }
        }
        sleep_ms(timing.post_release_ms);
        Ok(())
    }
}

impl InputInjector for WindowsInputInjector {
    type Modifier = ModifierKey;
    type Timing = CopyTiming;

    fn send_copy(
        &mut self,
        held_modifiers: &[Self::Modifier],
        timing: Self::Timing,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        let effective = Self::effective_held_modifiers(held_modifiers);
        let seq = build_copy_sequence(&effective, restore_modifiers);
        Self::emit_sequence(&seq, timing)
    }

    fn send_advanced_copy(
        &mut self,
        held_modifiers: &[Self::Modifier],
        timing: Self::Timing,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError> {
        let effective = Self::effective_held_modifiers(held_modifiers);
        let seq = build_advanced_copy_sequence(&effective, restore_modifiers);
        Self::emit_sequence(&seq, timing)
    }

    fn send_paste(
        &mut self,
        held_modifiers: &[Self::Modifier],
        timing: Self::Timing,
    ) -> Result<(), PlatformError> {
        let effective = Self::effective_held_modifiers(held_modifiers);
        let seq = build_paste_sequence(&effective, false);
        Self::emit_sequence(&seq, timing)
    }

    fn send_chat_command(
        &mut self,
        held_modifiers: &[Self::Modifier],
        submit: bool,
        timing: Self::Timing,
    ) -> Result<(), PlatformError> {
        let effective = Self::effective_held_modifiers(held_modifiers);
        let seq = build_chat_sequence(&effective, submit);
        Self::emit_sequence(&seq, timing)
    }
}

const fn map_modifier(modifier: ModifierKey) -> (VIRTUAL_KEY, bool) {
    match modifier {
        ModifierKey::LeftCtrl => (VK_LCONTROL, false),
        ModifierKey::RightCtrl => (VK_RCONTROL, true),
        ModifierKey::LeftShift => (VK_LSHIFT, false),
        ModifierKey::RightShift => (VK_RSHIFT, false),
        ModifierKey::LeftAlt => (VK_LMENU, false),
        ModifierKey::RightAlt => (VK_RMENU, true),
        ModifierKey::LeftMeta => (VK_LWIN, true),
        ModifierKey::RightMeta => (VK_RWIN, true),
    }
}

const fn map_key(key: InputKey) -> (VIRTUAL_KEY, bool) {
    match key {
        InputKey::Modifier(m) => map_modifier(m),
        InputKey::C => (VK_C, false),
        InputKey::V => (VK_V, false),
        InputKey::Enter => (VK_RETURN, false),
    }
}

fn sleep_ms(ms: u64) {
    if ms > 0 {
        thread::sleep(Duration::from_millis(ms));
    }
}
