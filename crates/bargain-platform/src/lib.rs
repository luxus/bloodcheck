//! Platform integration layer for `bargain_poe2` (Linux backends in [`linux`], shared traits in [`traits`]).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod clipboard;
pub mod error;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod log_tail;
pub mod platform_fs;
pub mod settings;
pub mod steam;
pub mod traits;

pub use clipboard::{
    ClipboardBackend, ClipboardTarget, CopyOutcome, WaylandClipboard, copy_item_with_sentinel,
    looks_like_poe2_item, make_sentinel,
};
pub use error::PlatformError;
#[cfg(target_os = "linux")]
pub use linux::compositor::{CompositorKind, detect_compositor, detect_compositor_from_vars};
#[cfg(target_os = "linux")]
pub use linux::hotkeys::{
    EvdevHotkeyListener, HotkeyBinding, HotkeyConfig, HotkeyEvent, HotkeyMatcher, MacroAction,
    check_evdev_keyboards_readable, parse_hotkey_spec,
};
#[cfg(target_os = "linux")]
pub use linux::hyprland::{
    ActiveWindow, CursorPos, HyprlandClient, HyprlandHotkeyManager, MonitorInfo,
    expand_rect_upward, format_hyprland_shortcut, is_poe2_window, placement_for_cursor,
    translate_to_output,
};
#[cfg(target_os = "linux")]
pub use linux::ipc::{
    TriggerCommand, TriggerServer, default_socket_path, send_trigger, send_trigger_at,
};
#[cfg(target_os = "linux")]
pub use linux::process::{
    GamescopeInfo, ProcStat, detect_gamescope, detect_gamescope_in, find_running_gamescope_poe2,
    find_running_gamescope_poe2_in, parse_proc_environ_var, parse_proc_stat,
};
#[cfg(target_os = "linux")]
pub use linux::uinput::{
    CopyTiming, InputKey, KeyAction, ModifierKey, UinputInjector, build_advanced_copy_sequence,
    build_chat_sequence, build_copy_sequence, build_paste_sequence, check_uinput_writable,
};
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
pub use steam::{discover_poe2_client_txt, parse_library_folders_vdf, poe2_client_txt_candidates};
pub use traits::{FocusContext, FocusProvider, HotkeyBackend, InputInjector, OverlayRect};
