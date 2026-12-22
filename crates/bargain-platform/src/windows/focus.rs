//! Win32 foreground window detection, PoE 2 elevation check, cursor, and per-monitor DPI queries.

use std::mem::size_of;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, GetLastError, LPARAM, POINT, RECT,
};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    MONITORINFOF_PRIMARY,
};

use crate::error::PlatformError;
use crate::geometry::{CursorPos, MonitorInfo};

/// Foreground window metadata resolved through Win32 APIs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowsForeground {
    pub process_name: String,
    pub title: String,
    pub pid: u32,
    pub is_poe2: bool,
    pub elevated_access_denied: bool,
}

/// Returns whether a Windows executable name (with or without `.exe`) belongs to Path of Exile 2.
#[must_use]
pub fn is_poe2_process_name(name: &str) -> bool {
    let base = name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(name)
        .trim()
        .to_ascii_lowercase();
    let stem = base.strip_suffix(".exe").unwrap_or(&base);
    matches!(
        stem,
        "pathofexile"
            | "pathofexile_x64"
            | "pathofexilesteam"
            | "pathofexile_x64steam"
            | "pathofexile_kg"
            | "pathofexile_x64_kg"
    ) || stem.starts_with("pathofexile")
}

/// Queries the currently focused Windows window, process name, and UIPI elevation status.
#[must_use]
pub fn query_foreground_window() -> WindowsForeground {
    // SAFETY: `GetForegroundWindow` takes no pointers and returns null when no window is active.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return WindowsForeground::default();
    }

    let mut pid: u32 = 0;
    // SAFETY: `hwnd` is non-null and `pid` is a valid stack slot.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, &raw mut pid);
    }

    let mut title_buf = [0u16; 256];
    // SAFETY: `hwnd` is non-null and `title_buf` is a valid writable UTF-16 slice.
    let title_len = unsafe {
        GetWindowTextW(
            hwnd,
            title_buf.as_mut_ptr(),
            i32::try_from(title_buf.len()).unwrap_or(256),
        )
    };
    let title = if title_len > 0 {
        let len = usize::try_from(title_len).unwrap_or(0).min(title_buf.len());
        String::from_utf16_lossy(&title_buf[..len])
    } else {
        String::new()
    };

    let mut process_name = String::new();
    let mut elevated_access_denied = false;
    if pid != 0 {
        // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only.
        let proc_handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if proc_handle.is_null() {
            // SAFETY: Reads the calling thread's Win32 error immediately after `OpenProcess`.
            if unsafe { GetLastError() } == ERROR_ACCESS_DENIED {
                elevated_access_denied = true;
            }
        } else {
            let mut path_buf = [0u16; 1024];
            let mut size = u32::try_from(path_buf.len()).unwrap_or(1024);
            // SAFETY: `proc_handle` is valid and `path_buf` holds `size` UTF-16 code units.
            let ok = unsafe {
                QueryFullProcessImageNameW(proc_handle, 0, path_buf.as_mut_ptr(), &raw mut size)
            };
            if ok != 0 && size > 0 {
                let len = usize::try_from(size).unwrap_or(0).min(path_buf.len());
                let full_path = String::from_utf16_lossy(&path_buf[..len]);
                full_path
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&full_path)
                    .clone_into(&mut process_name);
            }
            // SAFETY: Closes the handle obtained from `OpenProcess` above.
            unsafe {
                let _ = CloseHandle(proc_handle);
            }
        }
    }

    let is_poe2 = is_poe2_process_name(&process_name)
        || title.to_ascii_lowercase().contains("path of exile 2");
    WindowsForeground {
        process_name,
        title,
        pid,
        is_poe2,
        elevated_access_denied,
    }
}

/// Queries the global cursor position in physical desktop pixels.
///
/// # Errors
/// Returns [`PlatformError::WindowsApi`] if `GetCursorPos` fails.
pub fn cursor_pos() -> Result<CursorPos, PlatformError> {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: `pt` is a valid writable `POINT` on the stack.
    let ok = unsafe { GetCursorPos(&raw mut pt) };
    if ok == 0 {
        return Err(PlatformError::WindowsApi("GetCursorPos failed".into()));
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "desktop coordinates fit comfortably in f32 mantissa"
    )]
    Ok(CursorPos {
        x: pt.x as f32,
        y: pt.y as f32,
    })
}

struct EnumState {
    monitors: Vec<MonitorInfo>,
    foreground_monitor: HMONITOR,
}

unsafe extern "system" fn enum_monitor_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> windows_sys::core::BOOL {
    // SAFETY: `lparam` points to the live `EnumState` borrowed for the synchronous duration of
    // `EnumDisplayMonitors` on this thread.
    let state = unsafe { &mut *(lparam as *mut EnumState) };
    let mut info = MONITORINFO {
        cbSize: u32::try_from(size_of::<MONITORINFO>()).unwrap_or(0),
        rcMonitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    // SAFETY: `hmon` is provided by Windows and `info.cbSize` is initialized.
    if unsafe { GetMonitorInfoW(hmon, &raw mut info) } == 0 {
        return 1;
    }

    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    // SAFETY: `hmon` is valid and `dpi_x`/`dpi_y` are writable stack slots.
    let hr = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &raw mut dpi_x, &raw mut dpi_y) };
    let scale = if hr == 0 && dpi_x > 0 {
        #[allow(
            clippy::cast_precision_loss,
            reason = "monitor DPI values are small integers (96..480)"
        )]
        let s = dpi_x as f32 / 96.0;
        s
    } else {
        1.0
    };

    let width =
        u32::try_from(info.rcMonitor.right.saturating_sub(info.rcMonitor.left)).unwrap_or(0);
    let height =
        u32::try_from(info.rcMonitor.bottom.saturating_sub(info.rcMonitor.top)).unwrap_or(0);
    let id = i64::try_from(state.monitors.len()).unwrap_or(0);
    let focused = if state.foreground_monitor.is_null() {
        (info.dwFlags & MONITORINFOF_PRIMARY) != 0
    } else {
        hmon == state.foreground_monitor
    };
    state.monitors.push(MonitorInfo {
        id,
        name: format!("DISPLAY{}", id + 1),
        x: info.rcMonitor.left,
        y: info.rcMonitor.top,
        width,
        height,
        scale,
        focused,
    });
    1
}

/// Enumerates connected Windows displays in physical desktop pixels with per-monitor DPI scale.
///
/// # Errors
/// Returns [`PlatformError::WindowsApi`] if `EnumDisplayMonitors` fails.
pub fn monitors() -> Result<Vec<MonitorInfo>, PlatformError> {
    // SAFETY: `GetForegroundWindow` and `MonitorFromWindow` handle null cleanly.
    let fg_hwnd = unsafe { GetForegroundWindow() };
    let fg_mon = if fg_hwnd.is_null() {
        ptr::null_mut()
    } else {
        // SAFETY: `fg_hwnd` is non-null.
        unsafe { MonitorFromWindow(fg_hwnd, MONITOR_DEFAULTTONEAREST) }
    };
    let mut state = EnumState {
        monitors: Vec::new(),
        foreground_monitor: fg_mon,
    };
    // SAFETY: `state` lives for the entire synchronous `EnumDisplayMonitors` call.
    let ok = unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(enum_monitor_proc),
            (&raw mut state) as LPARAM,
        )
    };
    if ok == 0 && state.monitors.is_empty() {
        return Err(PlatformError::WindowsApi(
            "EnumDisplayMonitors failed".into(),
        ));
    }
    Ok(state.monitors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_poe2_process_names() {
        assert!(is_poe2_process_name("PathOfExileSteam.exe"));
        assert!(is_poe2_process_name("PathOfExile_x64.exe"));
        assert!(is_poe2_process_name(r"C:\Games\PathOfExile.exe"));
        assert!(!is_poe2_process_name("chrome.exe"));
        assert!(!is_poe2_process_name("notepad.exe"));
    }
}
