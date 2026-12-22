//! Cross-platform monitor geometry and overlay placement math.

use serde::Deserialize;

pub use crate::traits::OverlayRect;

/// Global cursor position in compositor-logical pixels (Linux) or physical desktop pixels (Windows).
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct CursorPos {
    pub x: f32,
    pub y: f32,
}

/// Monitor layout metadata used for cursor-anchored overlay placement and clamping.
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

/// Converts a global cursor coordinate into monitor-local coordinates.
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

fn normalized_scale(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn monitor_contains_logical(mon: &MonitorInfo, cursor: CursorPos) -> bool {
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
    let scale = normalized_scale(mon.scale);
    let x1 = x0 + (w / scale);
    let y1 = y0 + (h / scale);
    cursor.x >= x0 && cursor.x < x1 && cursor.y >= y0 && cursor.y < y1
}

fn monitor_contains_physical(mon: &MonitorInfo, cursor_phys: CursorPos) -> bool {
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
    cursor_phys.x >= x0 && cursor_phys.x < x0 + w && cursor_phys.y >= y0 && cursor_phys.y < y0 + h
}

/// Returns the logical pixel height of the monitor containing `cursor` (logical coords).
#[must_use]
pub fn monitor_logical_height_for(cursor: CursorPos, monitors: &[MonitorInfo]) -> Option<f32> {
    monitors
        .iter()
        .find(|m| monitor_contains_logical(m, cursor))
        .or_else(|| monitors.iter().find(|m| m.focused))
        .or_else(|| monitors.first())
        .map(|m| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "monitor dimensions fit comfortably in f32 mantissa"
            )]
            let mh = m.height as f32;
            mh / normalized_scale(m.scale)
        })
}

/// Selects the monitor under `cursor` (Hyprland logical global coordinates, physical sizes) and
/// returns its name and a clamped monitor-local logical overlay rectangle.
#[must_use]
pub fn placement_for_cursor(
    cursor: CursorPos,
    monitors: &[MonitorInfo],
    popup_width: f32,
    popup_height: f32,
) -> (Option<String>, OverlayRect) {
    let selected = monitors
        .iter()
        .find(|m| monitor_contains_logical(m, cursor))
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

    let scale = normalized_scale(mon.scale);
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

/// Selects the monitor under `cursor_phys` (Win32 physical desktop pixels for both cursor and
/// monitor bounds) and returns its name and a clamped monitor-local logical rectangle matching
/// `rune`'s `OverlayPlacement::Rect` coordinate space.
#[must_use]
pub fn windows_placement_for_cursor(
    cursor_phys: CursorPos,
    monitors_phys: &[MonitorInfo],
    popup_width: f32,
    popup_height: f32,
) -> (Option<String>, OverlayRect) {
    let selected = monitors_phys
        .iter()
        .find(|m| monitor_contains_physical(m, cursor_phys))
        .or_else(|| monitors_phys.iter().find(|m| m.focused))
        .or_else(|| monitors_phys.first());

    let Some(mon) = selected else {
        return (
            None,
            translate_to_output(
                cursor_phys.x,
                cursor_phys.y,
                0.0,
                0.0,
                popup_width,
                popup_height,
            ),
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
    let scale = normalized_scale(mon.scale);
    let local_x = (cursor_phys.x - ox) / scale;
    let local_y = (cursor_phys.y - oy) / scale;
    let logical_w = mw / scale;
    let logical_h = mh / scale;
    let max_x = (logical_w - popup_width).max(0.0);
    let max_y = (logical_h - popup_height).max(0.0);

    (
        Some(mon.name.clone()),
        OverlayRect {
            x: local_x.clamp(0.0, max_x),
            y: local_y.clamp(0.0, max_y),
            width: popup_width,
            height: popup_height,
        },
    )
}

/// Returns the logical pixel height of the monitor containing `cursor_phys` (physical coords).
#[must_use]
pub fn windows_monitor_logical_height_for(
    cursor_phys: CursorPos,
    monitors_phys: &[MonitorInfo],
) -> Option<f32> {
    monitors_phys
        .iter()
        .find(|m| monitor_contains_physical(m, cursor_phys))
        .or_else(|| monitors_phys.iter().find(|m| m.focused))
        .or_else(|| monitors_phys.first())
        .map(|m| {
            #[allow(
                clippy::cast_precision_loss,
                reason = "monitor dimensions fit comfortably in f32 mantissa"
            )]
            let mh = m.height as f32;
            mh / normalized_scale(m.scale)
        })
}

/// Expands `current` upward toward `target_height`, anchoring its bottom edge and clamping to screen.
#[must_use]
pub fn expand_rect_upward(
    current: OverlayRect,
    target_height: f32,
    monitor_logical_height: Option<f32>,
) -> OverlayRect {
    const SCREEN_MARGIN: f32 = 24.0;
    const MAX_EXPANDED_HEIGHT: f32 = 1040.0;

    let max_h = match monitor_logical_height {
        Some(mon_h) if mon_h.is_finite() && mon_h > 0.0 => {
            (mon_h - 2.0 * SCREEN_MARGIN).clamp(480.0, MAX_EXPANDED_HEIGHT)
        }
        _ => MAX_EXPANDED_HEIGHT,
    };
    let next_h = target_height.clamp(current.height, max_h);
    if next_h <= current.height + 0.5 {
        return current;
    }

    let bottom = current.y + current.height;
    let mut next_y = (bottom - next_h).max(SCREEN_MARGIN);
    if let Some(mon_h) = monitor_logical_height
        && mon_h.is_finite()
        && mon_h > 0.0
    {
        next_y = next_y.clamp(0.0, (mon_h - next_h - SCREEN_MARGIN).max(0.0));
    }

    OverlayRect {
        x: current.x,
        y: next_y,
        width: current.width,
        height: next_h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_placement_scales_cursor_and_handles_negative_secondary_monitor() {
        let monitors = vec![
            MonitorInfo {
                id: 0,
                name: "DISPLAY1".into(),
                x: 0,
                y: 0,
                width: 3840,
                height: 2160,
                scale: 2.0,
                focused: true,
            },
            MonitorInfo {
                id: 1,
                name: "DISPLAY2".into(),
                x: -1920,
                y: 0,
                width: 1920,
                height: 1080,
                scale: 1.5,
                focused: false,
            },
        ];

        // 200% DPI primary monitor: physical (1000, 1800) -> logical (500, 900), clamped y.
        let (name, rect) = windows_placement_for_cursor(
            CursorPos {
                x: 1000.0,
                y: 1800.0,
            },
            &monitors,
            640.0,
            500.0,
        );
        assert_eq!(name.as_deref(), Some("DISPLAY1"));
        assert!((rect.x - 500.0).abs() < 0.01);
        assert!((rect.y - 580.0).abs() < 0.01);

        // 150% DPI left monitor at x=-1920: physical (-1620, 300) -> local (200, 200).
        let (name, rect) = windows_placement_for_cursor(
            CursorPos {
                x: -1620.0,
                y: 300.0,
            },
            &monitors,
            640.0,
            500.0,
        );
        assert_eq!(name.as_deref(), Some("DISPLAY2"));
        assert!((rect.x - 200.0).abs() < 0.01);
        assert!((rect.y - 200.0).abs() < 0.01);
        assert!(
            (windows_monitor_logical_height_for(
                CursorPos {
                    x: -1620.0,
                    y: 300.0
                },
                &monitors
            )
            .unwrap()
                - 720.0)
                .abs()
                < 0.01
        );
    }
}
