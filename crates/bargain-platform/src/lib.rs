//! Platform integration layer for `bargain_poe2` (OS backends in [`linux`] / [`windows`],
//! shared geometry/input/hotkey/IPC types at crate root, and abstract traits in [`traits`]).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod clipboard;
pub mod error;
pub mod geometry;
pub mod hotkey_types;
pub mod input_types;
pub mod ipc_types;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod log_tail;
pub mod platform_fs;
pub mod settings;
pub mod steam;
pub mod traits;
#[cfg(windows)]
pub mod windows;

pub use clipboard::{
    ClipboardBackend, ClipboardTarget, CopyOutcome, SystemClipboard, WaylandClipboard,
    copy_item_with_sentinel, looks_like_poe2_item, make_sentinel,
};
pub use error::PlatformError;
pub use geometry::{
    CursorPos, MonitorInfo, OverlayRect, expand_rect_upward, monitor_logical_height_for,
    placement_for_cursor, translate_to_output, windows_monitor_logical_height_for,
    windows_placement_for_cursor,
};
pub use hotkey_types::{
    HotkeyBinding, HotkeyConfig, HotkeyEvent, HotkeyInput, HotkeyKey, HotkeyMatcher, MacroAction,
    parse_hotkey_spec, parse_key_name,
};
pub use input_types::{
    CopyTiming, InputKey, KeyAction, ModifierKey, build_advanced_copy_sequence,
    build_chat_sequence, build_copy_sequence, build_paste_sequence, choose_copy_ctrl_key,
};
pub use ipc_types::TriggerCommand;
#[cfg(target_os = "linux")]
pub use linux::compositor::{CompositorKind, detect_compositor, detect_compositor_from_vars};
#[cfg(target_os = "linux")]
pub use linux::hotkeys::{EvdevHotkeyListener, check_evdev_keyboards_readable};
#[cfg(target_os = "linux")]
pub use linux::hyprland::{
    ActiveWindow, HyprlandClient, HyprlandHotkeyManager, format_hyprland_shortcut, is_poe2_window,
};
#[cfg(target_os = "linux")]
pub use linux::ipc::{TriggerServer, default_socket_path, send_trigger, send_trigger_at};
#[cfg(target_os = "linux")]
pub use linux::process::{
    GamescopeInfo, ProcStat, detect_gamescope, detect_gamescope_in, find_running_gamescope_poe2,
    find_running_gamescope_poe2_in, parse_proc_environ_var, parse_proc_stat,
};
#[cfg(target_os = "linux")]
pub use linux::uinput::{UinputInjector, check_uinput_writable};
#[cfg(target_os = "linux")]
pub use linux::x11_clipboard::X11Clipboard;
pub use log_tail::ClientLogTailer;
pub use platform_fs::default_config_dir;
pub use settings::{
    AppSettings, ChatCommand, RegexHotkey, SettingsStore, default_chat_commands, is_valid_macro_id,
    normalize_auto_search_mode, normalize_hotkey_backend, normalize_listing_status,
    normalize_preselect_mode, normalize_primary_currency, normalize_stat_fill_mode,
    normalize_theme,
};
pub use steam::{
    discover_poe2_client_txt, parse_library_folders_vdf, poe2_client_txt_candidates,
    poe2_windows_client_txt_candidates,
};
pub use traits::{FocusContext, FocusProvider, HotkeyBackend, InputInjector};
#[cfg(windows)]
pub use windows::console::{attach_parent_console, ensure_debug_console};
#[cfg(windows)]
pub use windows::focus::{
    WindowsForeground, cursor_pos, is_poe2_process_name, monitors, query_foreground_window,
};
#[cfg(windows)]
pub use windows::hotkeys::{
    WindowsHotkeyHandle, spawn_windows_hotkey_listener, vk_to_hotkey_input,
};
#[cfg(windows)]
pub use windows::input::WindowsInputInjector;
#[cfg(windows)]
pub use windows::ipc::{PIPE_NAME, TriggerServer, send_trigger};
#[cfg(windows)]
pub use windows::outside::WindowsOutsideWatcher;
#[cfg(windows)]
pub use windows::registry::{
    BROWSER_NATIVE_HOST_KEYS, native_messaging_host_registered_path, normalize_windows_path,
    register_native_messaging_host,
};
