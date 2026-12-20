//! Linux platform integration layer for Hyprland, `/dev/uinput`, clipboard, Gamescope, and Steam discovery.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod auth_browser;
pub mod cdp;
pub mod clipboard;
pub mod compositor;
pub mod error;
pub mod hyprland;
pub mod ipc;
pub mod log_tail;
pub mod process;
pub mod settings;
pub mod steam;
pub mod uinput;

pub use auth_browser::{
    AuthBrowserConfig, AuthBrowserOutcome, default_auth_profile_dir, discover_chromium_browser,
    extract_poe_cookies, is_trade_page_ready, run_auth_browser_session,
};
pub use cdp::{CdpClient, parse_devtools_active_port};
pub use clipboard::{
    ClipboardBackend, ClipboardTarget, CopyOutcome, WaylandClipboard, X11Clipboard,
    copy_item_with_sentinel, looks_like_poe2_item, make_sentinel,
};
pub use compositor::{CompositorKind, detect_compositor, detect_compositor_from_vars};
pub use error::PlatformError;
pub use hyprland::{
    ActiveWindow, CursorPos, HyprlandClient, MonitorInfo, OverlayRect, is_poe2_window,
    placement_for_cursor, translate_to_output,
};
pub use ipc::{TriggerCommand, TriggerServer, default_socket_path, send_trigger, send_trigger_at};
pub use log_tail::ClientLogTailer;
pub use process::{
    GamescopeInfo, ProcStat, detect_gamescope, detect_gamescope_in, find_running_gamescope_poe2,
    find_running_gamescope_poe2_in, parse_proc_environ_var, parse_proc_stat,
};
pub use settings::{AppSettings, SettingsStore, normalize_listing_status};
pub use steam::{discover_poe2_client_txt, parse_library_folders_vdf, poe2_client_txt_candidates};
pub use uinput::{
    CopyTiming, InputKey, KeyAction, ModifierKey, UinputInjector, build_copy_sequence,
    check_uinput_writable,
};
