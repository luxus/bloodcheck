//! Dedicated Win32 `WH_KEYBOARD_LL` global hotkey hook with live reload and PoE 2 focus gating.

use std::cell::RefCell;
use std::ptr;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F2, VK_F3, VK_F4, VK_F5,
    VK_F6, VK_F7, VK_F8, VK_F9, VK_F10, VK_F11, VK_F12, VK_F13, VK_F14, VK_F15, VK_F16, VK_F17,
    VK_F18, VK_F19, VK_F20, VK_F21, VK_F22, VK_F23, VK_F24, VK_HOME, VK_INSERT, VK_LCONTROL,
    VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_OEM_1, VK_OEM_2, VK_OEM_3,
    VK_OEM_4, VK_OEM_5, VK_OEM_6, VK_OEM_7, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_OEM_PLUS,
    VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
    PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN,
    WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::error::PlatformError;
use crate::hotkey_types::{HotkeyConfig, HotkeyEvent, HotkeyInput, HotkeyKey, HotkeyMatcher};
use crate::input_types::ModifierKey;
use crate::windows::focus::query_foreground_window;

/// Pure decision tracker for `WH_KEYBOARD_LL` preventing auto-repeat flicker and stuck modifiers.
struct WindowsHookTracker {
    matcher: HotkeyMatcher,
    consumed_keys: u128,
}

impl WindowsHookTracker {
    const fn new(config: HotkeyConfig) -> Self {
        Self {
            matcher: HotkeyMatcher::new(config),
            consumed_keys: 0,
        }
    }

    fn set_config(&mut self, config: HotkeyConfig) -> Option<HotkeyEvent> {
        self.matcher.set_config(config)
    }

    /// Processes a single key event and returns `(event_to_emit, should_consume)`.
    fn process_input(
        &mut self,
        input: HotkeyInput,
        pressed: bool,
        is_poe2_focused: impl FnOnce() -> bool,
        allow_unfocused: bool,
    ) -> (Option<HotkeyEvent>, bool) {
        match input {
            HotkeyInput::Modifier(_) => {
                let ev = self.matcher.handle_input(input, pressed);
                // Never consume modifier edges so Ctrl/Alt/Shift/Win cannot get stuck.
                (ev, false)
            }
            HotkeyInput::Key(key) => {
                let bit = 1u128 << (key as u8);
                if pressed {
                    // Suppress OS key-repeat events for an already-consumed hotkey key.
                    if (self.consumed_keys & bit) != 0 {
                        return (None, true);
                    }
                    let Some(event) = self.matcher.handle_input(input, true) else {
                        return (None, false);
                    };
                    let should_fire = matches!(event, HotkeyEvent::OpenSettings)
                        || allow_unfocused
                        || is_poe2_focused();
                    if should_fire {
                        self.consumed_keys |= bit;
                        (Some(event), true)
                    } else {
                        if matches!(event, HotkeyEvent::PriceCheckHoldPressed { .. }) {
                            self.matcher.cancel_hold();
                        }
                        (None, false)
                    }
                } else {
                    let was_consumed = (self.consumed_keys & bit) != 0;
                    self.consumed_keys &= !bit;
                    let ev = self.matcher.handle_input(input, false);
                    (ev, was_consumed)
                }
            }
        }
    }
}

struct HookState {
    tracker: WindowsHookTracker,
    pending_reload: Arc<Mutex<Option<HotkeyConfig>>>,
    event_tx: mpsc::Sender<HotkeyEvent>,
    allow_unfocused: bool,
}

thread_local! {
    static HOOK_STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

/// Handle controlling the dedicated Win32 `WH_KEYBOARD_LL` hotkey hook thread.
pub struct WindowsHotkeyHandle {
    pending_reload: Arc<Mutex<Option<HotkeyConfig>>>,
    thread_id: u32,
}

impl WindowsHotkeyHandle {
    /// Queues a live configuration update picked up immediately by the hook callback.
    pub fn update_config(&self, config: HotkeyConfig) {
        if let Ok(mut guard) = self.pending_reload.lock() {
            *guard = Some(config);
        }
    }
}

impl Drop for WindowsHotkeyHandle {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            // SAFETY: `thread_id` belongs to the hook thread running `GetMessageW`.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
        }
    }
}

/// Spawns a dedicated Win32 message-loop thread hosting a `WH_KEYBOARD_LL` hook.
///
/// # Errors
/// Returns [`PlatformError::WindowsApi`] if the hook cannot be installed.
pub fn spawn_windows_hotkey_listener(
    initial_config: HotkeyConfig,
    allow_unfocused: bool,
    event_tx: mpsc::Sender<HotkeyEvent>,
) -> Result<WindowsHotkeyHandle, PlatformError> {
    let pending_reload = Arc::new(Mutex::new(None));
    let reload_for_thread = Arc::clone(&pending_reload);
    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();

    thread::Builder::new()
        .name("bargain-win32-hotkeys".into())
        .spawn(move || {
            // SAFETY: Returns the calling OS thread ID with no preconditions.
            let thread_id = unsafe { GetCurrentThreadId() };
            HOOK_STATE.with(|slot| {
                *slot.borrow_mut() = Some(HookState {
                    tracker: WindowsHookTracker::new(initial_config),
                    pending_reload: reload_for_thread,
                    event_tx,
                    allow_unfocused,
                });
            });

            // SAFETY: `ll_keyboard_proc` uses the `"system"` ABI and operates strictly on the
            // thread-local `HOOK_STATE` initialized above.
            let hook = unsafe {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_keyboard_proc), ptr::null_mut(), 0)
            };
            if hook.is_null() {
                HOOK_STATE.with(|slot| {
                    *slot.borrow_mut() = None;
                });
                let _ = ready_tx.send(Err("SetWindowsHookExW(WH_KEYBOARD_LL) failed".into()));
                return;
            }
            let _ = ready_tx.send(Ok(thread_id));

            let mut msg = MSG {
                hwnd: ptr::null_mut(),
                message: 0,
                wParam: 0,
                lParam: 0,
                time: 0,
                pt: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 },
            };
            // SAFETY: Standard Win32 message pump required for `WH_KEYBOARD_LL` dispatch.
            while unsafe { GetMessageW(&raw mut msg, ptr::null_mut(), 0, 0) } > 0 {}

            // SAFETY: Removes the hook installed on this thread before clearing thread-local state.
            unsafe {
                let _ = UnhookWindowsHookEx(hook);
            }
            HOOK_STATE.with(|slot| {
                *slot.borrow_mut() = None;
            });
        })
        .map_err(|err| PlatformError::WindowsApi(format!("spawn hotkey thread: {err}")))?;

    match ready_rx.recv() {
        Ok(Ok(thread_id)) => Ok(WindowsHotkeyHandle {
            pending_reload,
            thread_id,
        }),
        Ok(Err(msg)) => Err(PlatformError::WindowsApi(msg)),
        Err(_) => Err(PlatformError::WindowsApi(
            "hotkey hook thread exited before initialization".into(),
        )),
    }
}

unsafe extern "system" fn ll_keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let is_action = i32::try_from(HC_ACTION).is_ok_and(|a| code == a);
    if is_action && lparam != 0 {
        // SAFETY: Windows passes a valid `KBDLLHOOKSTRUCT` pointer when `code == HC_ACTION`.
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if (kb.flags & LLKHF_INJECTED) != 0 {
            // SAFETY: Always pass our own `SendInput` events straight through.
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }
        let msg = u32::try_from(wparam).unwrap_or(0);
        let pressed = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
        let released = matches!(msg, WM_KEYUP | WM_SYSKEYUP);
        if (pressed || released)
            && let Ok(vk) = u16::try_from(kb.vkCode)
            && let Some(input) = vk_to_hotkey_input(vk)
        {
            let consume = HOOK_STATE.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let Some(state) = borrow.as_mut() else {
                    return false;
                };
                if let Ok(mut guard) = state.pending_reload.try_lock()
                    && let Some(next_cfg) = guard.take()
                    && let Some(release_ev) = state.tracker.set_config(next_cfg)
                {
                    let _ = state.event_tx.send(release_ev);
                }

                let (event, consume) = state.tracker.process_input(
                    input,
                    pressed,
                    || query_foreground_window().is_poe2,
                    state.allow_unfocused,
                );
                if let Some(ev) = event {
                    let _ = state.event_tx.send(ev);
                }
                consume
            });
            if consume {
                return 1;
            }
        }
    }
    // SAFETY: Forwards unhandled key events to the next hook in the chain.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

/// Maps a Win32 virtual key code into a platform-neutral [`HotkeyInput`].
#[allow(
    clippy::too_many_lines,
    reason = "complete 1:1 Win32 VK_* to HotkeyInput mapping"
)]
#[must_use]
pub fn vk_to_hotkey_input(vk: u16) -> Option<HotkeyInput> {
    let modifier = match vk {
        VK_LCONTROL | VK_CONTROL => Some(ModifierKey::LeftCtrl),
        VK_RCONTROL => Some(ModifierKey::RightCtrl),
        VK_LMENU | VK_MENU => Some(ModifierKey::LeftAlt),
        VK_RMENU => Some(ModifierKey::RightAlt),
        VK_LSHIFT | VK_SHIFT => Some(ModifierKey::LeftShift),
        VK_RSHIFT => Some(ModifierKey::RightShift),
        VK_LWIN => Some(ModifierKey::LeftMeta),
        VK_RWIN => Some(ModifierKey::RightMeta),
        _ => None,
    };
    if let Some(m) = modifier {
        return Some(HotkeyInput::Modifier(m));
    }

    let key = match vk {
        0x41 => HotkeyKey::A,
        0x42 => HotkeyKey::B,
        0x43 => HotkeyKey::C,
        0x44 => HotkeyKey::D,
        0x45 => HotkeyKey::E,
        0x46 => HotkeyKey::F,
        0x47 => HotkeyKey::G,
        0x48 => HotkeyKey::H,
        0x49 => HotkeyKey::I,
        0x4A => HotkeyKey::J,
        0x4B => HotkeyKey::K,
        0x4C => HotkeyKey::L,
        0x4D => HotkeyKey::M,
        0x4E => HotkeyKey::N,
        0x4F => HotkeyKey::O,
        0x50 => HotkeyKey::P,
        0x51 => HotkeyKey::Q,
        0x52 => HotkeyKey::R,
        0x53 => HotkeyKey::S,
        0x54 => HotkeyKey::T,
        0x55 => HotkeyKey::U,
        0x56 => HotkeyKey::V,
        0x57 => HotkeyKey::W,
        0x58 => HotkeyKey::X,
        0x59 => HotkeyKey::Y,
        0x5A => HotkeyKey::Z,
        0x30 => HotkeyKey::Digit0,
        0x31 => HotkeyKey::Digit1,
        0x32 => HotkeyKey::Digit2,
        0x33 => HotkeyKey::Digit3,
        0x34 => HotkeyKey::Digit4,
        0x35 => HotkeyKey::Digit5,
        0x36 => HotkeyKey::Digit6,
        0x37 => HotkeyKey::Digit7,
        0x38 => HotkeyKey::Digit8,
        0x39 => HotkeyKey::Digit9,
        VK_F1 => HotkeyKey::F1,
        VK_F2 => HotkeyKey::F2,
        VK_F3 => HotkeyKey::F3,
        VK_F4 => HotkeyKey::F4,
        VK_F5 => HotkeyKey::F5,
        VK_F6 => HotkeyKey::F6,
        VK_F7 => HotkeyKey::F7,
        VK_F8 => HotkeyKey::F8,
        VK_F9 => HotkeyKey::F9,
        VK_F10 => HotkeyKey::F10,
        VK_F11 => HotkeyKey::F11,
        VK_F12 => HotkeyKey::F12,
        VK_F13 => HotkeyKey::F13,
        VK_F14 => HotkeyKey::F14,
        VK_F15 => HotkeyKey::F15,
        VK_F16 => HotkeyKey::F16,
        VK_F17 => HotkeyKey::F17,
        VK_F18 => HotkeyKey::F18,
        VK_F19 => HotkeyKey::F19,
        VK_F20 => HotkeyKey::F20,
        VK_F21 => HotkeyKey::F21,
        VK_F22 => HotkeyKey::F22,
        VK_F23 => HotkeyKey::F23,
        VK_F24 => HotkeyKey::F24,
        VK_ESCAPE => HotkeyKey::Escape,
        VK_RETURN => HotkeyKey::Enter,
        VK_SPACE => HotkeyKey::Space,
        VK_TAB => HotkeyKey::Tab,
        VK_BACK => HotkeyKey::Backspace,
        VK_DELETE => HotkeyKey::Delete,
        VK_INSERT => HotkeyKey::Insert,
        VK_HOME => HotkeyKey::Home,
        VK_END => HotkeyKey::End,
        VK_PRIOR => HotkeyKey::PageUp,
        VK_NEXT => HotkeyKey::PageDown,
        VK_LEFT => HotkeyKey::Left,
        VK_RIGHT => HotkeyKey::Right,
        VK_UP => HotkeyKey::Up,
        VK_DOWN => HotkeyKey::Down,
        VK_SNAPSHOT => HotkeyKey::PrintScreen,
        VK_OEM_MINUS => HotkeyKey::Minus,
        VK_OEM_PLUS => HotkeyKey::Equal,
        VK_OEM_COMMA => HotkeyKey::Comma,
        VK_OEM_PERIOD => HotkeyKey::Period,
        VK_OEM_2 => HotkeyKey::Slash,
        VK_OEM_1 => HotkeyKey::Semicolon,
        VK_OEM_7 => HotkeyKey::Apostrophe,
        VK_OEM_4 => HotkeyKey::LeftBracket,
        VK_OEM_6 => HotkeyKey::RightBracket,
        VK_OEM_5 => HotkeyKey::Backslash,
        VK_OEM_3 => HotkeyKey::Grave,
        _ => return None,
    };
    Some(HotkeyInput::Key(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AppSettings;

    #[test]
    fn hold_suppresses_auto_repeats_and_consumes_until_keyup() {
        let mut tracker =
            WindowsHookTracker::new(HotkeyConfig::from_settings(&AppSettings::default()));

        let (ev, consume) = tracker.process_input(
            HotkeyInput::Modifier(ModifierKey::LeftCtrl),
            true,
            || true,
            false,
        );
        assert_eq!(ev, None);
        assert!(!consume);

        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), true, || true, false);
        assert_eq!(
            ev,
            Some(HotkeyEvent::PriceCheckHoldPressed {
                held_modifiers: vec![ModifierKey::LeftCtrl],
            })
        );
        assert!(consume);

        for _ in 0..5 {
            let (ev, consume) =
                tracker.process_input(HotkeyInput::Key(HotkeyKey::D), true, || true, false);
            assert_eq!(ev, None);
            assert!(consume);
        }

        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), false, || true, false);
        assert_eq!(ev, Some(HotkeyEvent::PriceCheckHoldReleased));
        assert!(consume);
    }

    #[test]
    fn releasing_ctrl_before_d_never_sticks_ctrl_and_suppresses_d_repeats() {
        let mut tracker =
            WindowsHookTracker::new(HotkeyConfig::from_settings(&AppSettings::default()));

        tracker.process_input(
            HotkeyInput::Modifier(ModifierKey::LeftCtrl),
            true,
            || true,
            false,
        );
        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), true, || true, false);
        assert!(matches!(
            ev,
            Some(HotkeyEvent::PriceCheckHoldPressed { .. })
        ));
        assert!(consume);

        let (ev, consume) = tracker.process_input(
            HotkeyInput::Modifier(ModifierKey::LeftCtrl),
            false,
            || false,
            false,
        );
        assert_eq!(ev, Some(HotkeyEvent::PriceCheckHoldReleased));
        assert!(!consume);

        // Repeats of D while D is still physically down are still consumed and silent.
        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), true, || true, false);
        assert_eq!(ev, None);
        assert!(consume);

        // Releasing D consumes the matching key-up without emitting a duplicate release.
        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), false, || true, false);
        assert_eq!(ev, None);
        assert!(consume);
    }

    #[test]
    fn unfocused_hold_chord_is_not_consumed_or_stuck() {
        let mut tracker =
            WindowsHookTracker::new(HotkeyConfig::from_settings(&AppSettings::default()));

        tracker.process_input(
            HotkeyInput::Modifier(ModifierKey::LeftCtrl),
            true,
            || false,
            false,
        );
        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), true, || false, false);
        assert_eq!(ev, None);
        assert!(!consume);

        let (ev, consume) =
            tracker.process_input(HotkeyInput::Key(HotkeyKey::D), false, || false, false);
        assert_eq!(ev, None);
        assert!(!consume);
    }
}
