//! Error types describing Linux desktop and input failure causes honestly.

use std::error::Error;
use std::fmt;

/// Honest failure causes for Linux desktop, IPC, clipboard, and input prerequisites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    /// Current user cannot write `/dev/uinput` (check NixOS `hardware.uinput.enable` and group `uinput`).
    UinputPermissionDenied,
    /// Opening or writing to the `/dev/uinput` virtual device failed.
    UinputIo(String),
    /// Hyprland IPC sockets are missing or unreachable.
    HyprlandUnavailable(String),
    /// Hyprland IPC returned malformed, oversized, or unexpected JSON.
    HyprlandProtocol(String),
    /// Host Wayland clipboard backend could not be opened or accessed.
    ClipboardUnavailable(String),
    /// Gamescope inner XWayland clipboard bridge failed.
    GamescopeBridge(String),
    /// Local trigger IPC socket or named pipe error.
    IpcSocket(String),
    /// Native Windows API call failed.
    WindowsApi(String),
    /// Target PoE 2 process is running elevated (Administrator) while `bargain_poe2` is not.
    ElevatedTargetProcess,
    /// A blocking platform operation exceeded its deadline.
    Timeout,
    /// Clipboard changed after `Ctrl+C`, but did not contain PoE 2 item text.
    NoItemCopied,
    /// Reading or writing persistent user settings failed.
    SettingsIo(String),
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UinputPermissionDenied => {
                write!(
                    f,
                    "no write access to /dev/uinput (verify group membership with `test -w /dev/uinput`)"
                )
            }
            Self::UinputIo(detail) => write!(f, "/dev/uinput error: {detail}"),
            Self::HyprlandUnavailable(detail) => write!(f, "Hyprland IPC unavailable: {detail}"),
            Self::HyprlandProtocol(detail) => write!(f, "Hyprland IPC protocol error: {detail}"),
            Self::ClipboardUnavailable(detail) => write!(f, "clipboard unavailable: {detail}"),
            Self::GamescopeBridge(detail) => write!(f, "Gamescope X11 bridge error: {detail}"),
            Self::IpcSocket(detail) => write!(f, "trigger IPC socket error: {detail}"),
            Self::WindowsApi(detail) => write!(f, "Windows API error: {detail}"),
            Self::ElevatedTargetProcess => write!(
                f,
                "Path of Exile 2 is running as Administrator — restart bargain_poe2 as Administrator"
            ),
            Self::Timeout => write!(f, "platform operation timed out"),
            Self::NoItemCopied => write!(f, "clipboard did not contain PoE 2 item text"),
            Self::SettingsIo(detail) => write!(f, "settings I/O error: {detail}"),
        }
    }
}

impl Error for PlatformError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uinput_error_mentions_check_command() {
        let msg = PlatformError::UinputPermissionDenied.to_string();
        assert!(msg.contains("/dev/uinput") && msg.contains("test -w /dev/uinput"));
    }

    #[test]
    fn distinct_platform_errors_keep_causes_separate() {
        let hypr = PlatformError::HyprlandUnavailable("missing env".into()).to_string();
        let gamescope = PlatformError::GamescopeBridge("bad display".into()).to_string();
        let timeout = PlatformError::Timeout.to_string();
        assert!(hypr.contains("Hyprland") && !hypr.contains("Gamescope"));
        assert!(gamescope.contains("Gamescope") && !gamescope.contains("Hyprland"));
        assert!(timeout.contains("timed out"));
    }
}
