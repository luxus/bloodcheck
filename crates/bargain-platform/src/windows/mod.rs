//! Native Windows platform backends (`SendInput`, `WH_KEYBOARD_LL`, Win32 focus/DPI, named pipe).

pub mod console;
pub mod focus;
pub mod hotkeys;
pub mod input;
pub mod ipc;
pub mod outside;
pub mod registry;

pub use console::{attach_parent_console, ensure_debug_console};
pub use focus::{
    WindowsForeground, cursor_pos, is_poe2_process_name, monitors, query_foreground_window,
};
pub use hotkeys::{WindowsHotkeyHandle, spawn_windows_hotkey_listener, vk_to_hotkey_input};
pub use input::WindowsInputInjector;
pub use ipc::{PIPE_NAME, TriggerServer, send_trigger};
pub use outside::WindowsOutsideWatcher;
pub use registry::{
    BROWSER_NATIVE_HOST_KEYS, native_messaging_host_registered_path, normalize_windows_path,
    register_native_messaging_host,
};
