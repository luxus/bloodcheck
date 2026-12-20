//! Linux platform integration layer for Hyprland, `/dev/uinput`, clipboard, Gamescope, and Steam discovery.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod clipboard;
pub mod compositor;
pub mod error;
pub mod hotkeys;
pub mod hyprland;
pub mod ipc;
pub mod log_tail;
pub mod process;
pub mod settings;
pub mod steam;
pub mod uinput;

pub use clipboard::{
    ClipboardBackend, ClipboardTarget, CopyOutcome, WaylandClipboard, X11Clipboard,
    copy_item_with_sentinel, looks_like_poe2_item, make_sentinel,
};
pub use compositor::{CompositorKind, detect_compositor, detect_compositor_from_vars};
pub use error::PlatformError;
pub use hotkeys::{
    EvdevHotkeyListener, HotkeyBinding, HotkeyConfig, HotkeyEvent, HotkeyMatcher, MacroAction,
    check_evdev_keyboards_readable, parse_hotkey_spec,
};
pub use hyprland::{
    ActiveWindow, CursorPos, HyprlandClient, HyprlandHotkeyManager, MonitorInfo, OverlayRect,
    format_hyprland_shortcut, is_poe2_window, placement_for_cursor, translate_to_output,
};
pub use ipc::{TriggerCommand, TriggerServer, default_socket_path, send_trigger, send_trigger_at};
pub use log_tail::ClientLogTailer;
pub use process::{
    GamescopeInfo, ProcStat, detect_gamescope, detect_gamescope_in, find_running_gamescope_poe2,
    find_running_gamescope_poe2_in, parse_proc_environ_var, parse_proc_stat,
};
pub use settings::{
    AppSettings, ChatCommand, RegexHotkey, SettingsStore, default_chat_commands, is_valid_macro_id,
    normalize_auto_search_mode, normalize_hotkey_backend, normalize_listing_status,
    normalize_preselect_mode, normalize_primary_currency, normalize_stat_fill_mode,
    normalize_theme,
};
pub use steam::{discover_poe2_client_txt, parse_library_folders_vdf, poe2_client_txt_candidates};
pub use uinput::{
    CopyTiming, InputKey, KeyAction, ModifierKey, UinputInjector, build_advanced_copy_sequence,
    build_chat_sequence, build_copy_sequence, build_paste_sequence, check_uinput_writable,
};
