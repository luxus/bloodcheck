//! Linux platform integration foundations for Hyprland, `/dev/uinput`, and clipboard access.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::error::Error;
use std::fmt;

/// Honest failure causes for Linux desktop and input prerequisites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlatformError {
    /// Current user cannot write `/dev/uinput` (check NixOS `hardware.uinput.enable` and group `uinput`).
    UinputPermissionDenied,
    /// Hyprland IPC sockets are missing or unreachable.
    HyprlandUnavailable,
    /// Wayland or Gamescope XWayland clipboard bridge is unavailable.
    ClipboardUnavailable,
    /// A blocking platform operation exceeded its deadline.
    Timeout,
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
            Self::HyprlandUnavailable => write!(f, "Hyprland IPC socket is unavailable"),
            Self::ClipboardUnavailable => write!(f, "clipboard bridge is unavailable"),
            Self::Timeout => write!(f, "platform operation timed out"),
        }
    }
}

impl Error for PlatformError {}

/// Monitor-local logical rectangle for Wayland layer-shell overlay placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Converts a global cursor coordinate (e.g. from `hyprctl cursorpos`) into
/// monitor-local logical coordinates for `OverlayPlacement::Rect` combined with
/// `ExclusiveZone::Ignore`.
#[must_use]
pub fn translate_to_output(
    global_x: f32,
    global_y: f32,
    output_x: f32,
    output_y: f32,
    width: f32,
    height: f32,
) -> OverlayRect {
    OverlayRect {
        x: global_x - output_x,
        y: global_y - output_y,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_global_cursor_to_secondary_monitor_origin() {
        let rect = translate_to_output(2120.0, 540.0, 1920.0, 0.0, 420.0, 300.0);
        assert_eq!(
            rect,
            OverlayRect {
                x: 200.0,
                y: 540.0,
                width: 420.0,
                height: 300.0,
            }
        );
    }

    #[test]
    fn uinput_error_mentions_check_command() {
        let msg = PlatformError::UinputPermissionDenied.to_string();
        assert!(msg.contains("/dev/uinput") && msg.contains("test -w /dev/uinput"));
    }
}
