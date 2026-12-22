//! Native Windows platform backends (`SendInput`, `WH_KEYBOARD_LL`, Win32 focus/DPI, named pipe).

pub mod focus;
pub mod hotkeys;
pub mod input;
pub mod ipc;

pub use focus::{
    WindowsForeground, cursor_pos, is_poe2_process_name, monitors, query_foreground_window,
};
pub use hotkeys::{WindowsHotkeyHandle, spawn_windows_hotkey_listener, vk_to_hotkey_input};
pub use input::WindowsInputInjector;
pub use ipc::{PIPE_NAME, TriggerServer, send_trigger};
