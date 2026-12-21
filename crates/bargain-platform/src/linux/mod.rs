//! Linux-specific platform backends (Hyprland IPC, `evdev`, `/dev/uinput`, Gamescope, Unix sockets).

pub mod compositor;
pub mod hotkeys;
pub mod hyprland;
pub mod ipc;
pub mod process;
pub mod uinput;
pub mod x11_clipboard;
