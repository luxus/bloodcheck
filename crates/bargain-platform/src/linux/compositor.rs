//! Lightweight Wayland compositor classification for `zwlr_layer_shell_v1` fallback support.

use std::env;

/// Active desktop environment class detected from session environment variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompositorKind {
    /// Hyprland with full `.socket.sock` IPC for cursor, monitor, and active-window queries.
    Hyprland,
    /// Non-Hyprland Wayland session (e.g. Sway, River, Niri) supporting `zwlr_layer_shell_v1`.
    LayerShellGeneric,
    /// No recognised Wayland session environment variable is set.
    Unknown,
}

/// Classifies the compositor from explicit `HYPRLAND_INSTANCE_SIGNATURE` and `WAYLAND_DISPLAY` values.
#[must_use]
pub fn detect_compositor_from_vars(
    hyprland_sig: Option<&str>,
    wayland_display: Option<&str>,
) -> CompositorKind {
    if hyprland_sig.is_some_and(|s| !s.trim().is_empty()) {
        return CompositorKind::Hyprland;
    }
    if wayland_display.is_some_and(|s| !s.trim().is_empty()) {
        return CompositorKind::LayerShellGeneric;
    }
    CompositorKind::Unknown
}

/// Classifies the current process's Wayland compositor from environment variables.
#[must_use]
pub fn detect_compositor() -> CompositorKind {
    let hyprland_sig = env::var("HYPRLAND_INSTANCE_SIGNATURE").ok();
    let wayland_display = env::var("WAYLAND_DISPLAY").ok();
    detect_compositor_from_vars(hyprland_sig.as_deref(), wayland_display.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_hyprland_generic_wayland_and_unknown() {
        assert_eq!(
            detect_compositor_from_vars(Some("abc123"), Some("wayland-1")),
            CompositorKind::Hyprland
        );
        assert_eq!(
            detect_compositor_from_vars(Some("abc123"), None),
            CompositorKind::Hyprland
        );
        assert_eq!(
            detect_compositor_from_vars(None, Some("wayland-1")),
            CompositorKind::LayerShellGeneric
        );
        assert_eq!(
            detect_compositor_from_vars(Some("  "), Some("wayland-0")),
            CompositorKind::LayerShellGeneric
        );
        assert_eq!(
            detect_compositor_from_vars(None, None),
            CompositorKind::Unknown
        );
        assert_eq!(
            detect_compositor_from_vars(Some(""), Some("")),
            CompositorKind::Unknown
        );
    }
}
