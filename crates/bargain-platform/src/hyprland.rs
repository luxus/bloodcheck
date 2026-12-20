//! Hyprland Unix domain socket IPC client and monitor-local placement math.

use std::env;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::error::PlatformError;

const IPC_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_RESPONSE_BYTES: u64 = 256 * 1024;
const POE2_STEAM_APP_ID: &str = "2694490";

/// Global logical cursor position reported by Hyprland.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct CursorPos {
    pub x: f32,
    pub y: f32,
}

/// Active window metadata returned by `j/activewindow`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ActiveWindow {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pid: i64,
    #[serde(default)]
    pub monitor: i64,
    #[serde(default)]
    pub xwayland: bool,
    #[serde(default)]
    pub fullscreen: i64,
}

/// Monitor layout metadata returned by `j/monitors`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonitorInfo {
    pub id: i64,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    #[serde(default)]
    pub focused: bool,
}

/// Monitor-local logical rectangle for Wayland layer-shell overlay placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Direct request client for Hyprland's `.socket.sock`.
#[derive(Clone, Debug)]
pub struct HyprlandClient {
    socket_path: PathBuf,
}

impl HyprlandClient {
    /// Builds a client from `XDG_RUNTIME_DIR` and `HYPRLAND_INSTANCE_SIGNATURE`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] when required environment
    /// variables or the socket path are missing.
    pub fn from_env() -> Result<Self, PlatformError> {
        let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
            .ok_or_else(|| PlatformError::HyprlandUnavailable("XDG_RUNTIME_DIR is unset".into()))?;
        let signature = env::var_os("HYPRLAND_INSTANCE_SIGNATURE").ok_or_else(|| {
            PlatformError::HyprlandUnavailable("HYPRLAND_INSTANCE_SIGNATURE is unset".into())
        })?;
        let socket_path = PathBuf::from(runtime_dir)
            .join("hypr")
            .join(signature)
            .join(".socket.sock");
        if !socket_path.exists() {
            return Err(PlatformError::HyprlandUnavailable(format!(
                "socket not found at {}",
                socket_path.display()
            )));
        }
        Ok(Self { socket_path })
    }

    /// Creates a client pointing at an explicit socket path.
    #[must_use]
    pub fn from_socket_path(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
        }
    }

    /// Returns the socket path this client connects to.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Queries global cursor coordinates via `j/cursorpos`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] on malformed or oversized replies.
    pub fn cursor_pos(&self) -> Result<CursorPos, PlatformError> {
        let body = self.request("j/cursorpos")?;
        parse_cursor_pos(&body)
    }

    /// Queries the currently focused window via `j/activewindow`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] on malformed or oversized replies.
    pub fn active_window(&self) -> Result<Option<ActiveWindow>, PlatformError> {
        let body = self.request("j/activewindow")?;
        parse_active_window(&body)
    }

    /// Queries connected monitors via `j/monitors`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] on malformed or oversized replies.
    pub fn monitors(&self) -> Result<Vec<MonitorInfo>, PlatformError> {
        let body = self.request("j/monitors")?;
        parse_monitors(&body)
    }

    fn request(&self, command: &str) -> Result<String, PlatformError> {
        let mut stream = UnixStream::connect(&self.socket_path).map_err(|err| {
            PlatformError::HyprlandUnavailable(format!(
                "connect {}: {err}",
                self.socket_path.display()
            ))
        })?;
        stream
            .set_read_timeout(Some(IPC_TIMEOUT))
            .map_err(|err| PlatformError::HyprlandUnavailable(err.to_string()))?;
        stream
            .set_write_timeout(Some(IPC_TIMEOUT))
            .map_err(|err| PlatformError::HyprlandUnavailable(err.to_string()))?;
        stream
            .write_all(command.as_bytes())
            .map_err(|err| PlatformError::HyprlandUnavailable(err.to_string()))?;

        let mut bytes = Vec::new();
        stream
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| {
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) {
                    PlatformError::Timeout
                } else {
                    PlatformError::HyprlandUnavailable(err.to_string())
                }
            })?;

        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err(PlatformError::HyprlandProtocol(format!(
                "response exceeded {MAX_RESPONSE_BYTES} byte limit"
            )));
        }

        String::from_utf8(bytes)
            .map_err(|err| PlatformError::HyprlandProtocol(format!("non-UTF-8 response: {err}")))
    }
}

/// Parses JSON returned by Hyprland's `j/cursorpos`.
///
/// # Errors
/// Returns [`PlatformError::HyprlandProtocol`] if JSON parsing fails.
pub fn parse_cursor_pos(json: &str) -> Result<CursorPos, PlatformError> {
    serde_json::from_str(json)
        .map_err(|err| PlatformError::HyprlandProtocol(format!("cursorpos JSON: {err}")))
}

/// Parses JSON returned by Hyprland's `j/activewindow`.
///
/// Returns `Ok(None)` when Hyprland reports `{}` (no active window).
///
/// # Errors
/// Returns [`PlatformError::HyprlandProtocol`] if JSON parsing fails.
pub fn parse_active_window(json: &str) -> Result<Option<ActiveWindow>, PlatformError> {
    let win: ActiveWindow = serde_json::from_str(json)
        .map_err(|err| PlatformError::HyprlandProtocol(format!("activewindow JSON: {err}")))?;
    if win.address.is_empty() && win.pid == 0 && win.class.is_empty() && win.title.is_empty() {
        return Ok(None);
    }
    Ok(Some(win))
}

/// Parses JSON returned by Hyprland's `j/monitors`.
///
/// # Errors
/// Returns [`PlatformError::HyprlandProtocol`] if JSON parsing fails.
pub fn parse_monitors(json: &str) -> Result<Vec<MonitorInfo>, PlatformError> {
    serde_json::from_str(json)
        .map_err(|err| PlatformError::HyprlandProtocol(format!("monitors JSON: {err}")))
}

/// Returns whether the given window metadata looks like Path of Exile 2.
#[must_use]
pub fn is_poe2_window(win: &ActiveWindow) -> bool {
    let class = win.class.to_ascii_lowercase();
    let title = win.title.to_ascii_lowercase();
    class.contains(POE2_STEAM_APP_ID)
        || class.contains("pathofexile")
        || title.contains("path of exile 2")
}

/// Converts a global cursor coordinate into monitor-local logical coordinates
/// for `OverlayPlacement::Rect` combined with `ExclusiveZone::Ignore`.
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

/// Selects the monitor under `cursor` (falling back to the focused monitor) and
/// returns its name and a clamped monitor-local overlay rectangle.
#[must_use]
pub fn placement_for_cursor(
    cursor: CursorPos,
    monitors: &[MonitorInfo],
    popup_width: f32,
    popup_height: f32,
) -> (Option<String>, OverlayRect) {
    let selected = monitors
        .iter()
        .find(|m| monitor_contains(m, cursor))
        .or_else(|| monitors.iter().find(|m| m.focused))
        .or_else(|| monitors.first());

    let Some(mon) = selected else {
        return (
            None,
            translate_to_output(cursor.x, cursor.y, 0.0, 0.0, popup_width, popup_height),
        );
    };

    #[allow(
        clippy::cast_precision_loss,
        reason = "monitor coordinates and dimensions fit comfortably in f32 mantissa"
    )]
    let (ox, oy, mw, mh) = (
        mon.x as f32,
        mon.y as f32,
        mon.width as f32,
        mon.height as f32,
    );
    let mut rect = translate_to_output(cursor.x, cursor.y, ox, oy, popup_width, popup_height);

    let scale = if mon.scale.is_finite() && mon.scale > 0.0 {
        mon.scale
    } else {
        1.0
    };
    let logical_w = mw / scale;
    let logical_h = mh / scale;
    if logical_w > 0.0 && logical_h > 0.0 {
        let max_x = (logical_w - popup_width).max(0.0);
        let max_y = (logical_h - popup_height).max(0.0);
        rect.x = rect.x.clamp(0.0, max_x);
        rect.y = rect.y.clamp(0.0, max_y);
    }

    (Some(mon.name.clone()), rect)
}

fn monitor_contains(mon: &MonitorInfo, cursor: CursorPos) -> bool {
    if mon.width == 0 || mon.height == 0 {
        return false;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "monitor coordinates and dimensions fit comfortably in f32 mantissa"
    )]
    let (x0, y0, w, h) = (
        mon.x as f32,
        mon.y as f32,
        mon.width as f32,
        mon.height as f32,
    );
    let scale = if mon.scale.is_finite() && mon.scale > 0.0 {
        mon.scale
    } else {
        1.0
    };
    let x1 = x0 + (w / scale);
    let y1 = y0 + (h / scale);
    cursor.x >= x0 && cursor.x < x1 && cursor.y >= y0 && cursor.y < y1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cursor_active_window_and_monitors() {
        let cursor = parse_cursor_pos(r#"{"x": 2120, "y": 540}"#).unwrap();
        assert_eq!(
            cursor,
            CursorPos {
                x: 2120.0,
                y: 540.0
            }
        );

        assert_eq!(parse_active_window("{}").unwrap(), None);

        let win = parse_active_window(
            r#"{"address":"0x123","class":"steam_app_2694490","title":"Path of Exile 2","pid":4242,"monitor":1,"xwayland":true,"fullscreen":2}"#,
        )
        .unwrap()
        .unwrap();
        assert!(is_poe2_window(&win));
        assert!(win.xwayland);

        let monitors = parse_monitors(
            r#"[
                {"id":0,"name":"DP-1","x":0,"y":0,"width":1920,"height":1080,"scale":1.0,"focused":false},
                {"id":1,"name":"DP-2","x":1920,"y":0,"width":2560,"height":1440,"scale":1.0,"focused":true}
            ]"#,
        )
        .unwrap();
        assert_eq!(monitors.len(), 2);

        let (name, rect) = placement_for_cursor(cursor, &monitors, 420.0, 300.0);
        assert_eq!(name.as_deref(), Some("DP-2"));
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
    fn clamps_overlay_inside_monitor_bounds() {
        let monitors = vec![MonitorInfo {
            id: 0,
            name: "DP-1".into(),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
            focused: true,
        }];
        let (_, rect) = placement_for_cursor(
            CursorPos {
                x: 1900.0,
                y: 1050.0,
            },
            &monitors,
            400.0,
            300.0,
        );
        assert_eq!(rect.x, 1520.0);
        assert_eq!(rect.y, 780.0);
    }

    #[test]
    fn rejects_invalid_json_with_protocol_error() {
        let err = parse_cursor_pos("not json").unwrap_err();
        assert!(matches!(err, PlatformError::HyprlandProtocol(_)));
    }

    #[test]
    fn detects_poe2_variants_and_rejects_unrelated_windows() {
        let wayland_win = ActiveWindow {
            class: "PathOfExileSteam.exe".into(),
            title: "Game".into(),
            ..ActiveWindow::default()
        };
        let other_win = ActiveWindow {
            class: "firefox".into(),
            title: "Browser".into(),
            ..ActiveWindow::default()
        };
        assert!(is_poe2_window(&wayland_win));
        assert!(!is_poe2_window(&other_win));
    }
}
