//! On-demand Win32 `WH_MOUSE_LL` outside-click watcher for dismissing overlay popups on Windows.
//!
//! `anomalyco/rune`'s `OverlaySpec::outside` is Wayland layer-shell only (`Unsupported` on
//! Windows). This watcher stays dormant (hook uninstalled) while no overlay popup is visible so
//! normal gameplay pays zero mouse-hook overhead, never swallows clicks, and dispatches dismissal
//! asynchronously outside the hook callback to avoid `LowLevelHooksTimeout`.

use std::cell::RefCell;
use std::ptr;
use std::sync::mpsc;
use std::thread;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EnumWindows, GetMessageW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, HC_ACTION, HHOOK, IsWindow, IsWindowVisible, LLMHF_INJECTED, MSG,
    MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT,
    WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};

use crate::error::PlatformError;

const WM_APP_SET_ACTIVE: u32 = WM_APP + 1;
const WM_APP_OUTSIDE_CLICK: u32 = WM_APP + 2;

/// Returns `true` when `msg` is a primary/secondary/middle/X mouse button press.
#[must_use]
pub const fn is_mouse_button_down_message(msg: u32) -> bool {
    matches!(
        msg,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    )
}

/// Returns `true` when `(x, y)` falls outside the half-open rectangle `[left, right) × [top, bottom)`.
///
/// Degenerate or empty rectangles (`right <= left || bottom <= top`) return `false` so a transient
/// uninitialized window rect never causes a spurious dismissal.
#[must_use]
pub const fn point_outside_rect(
    x: i32,
    y: i32,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
) -> bool {
    if right <= left || bottom <= top {
        return false;
    }
    x < left || x >= right || y < top || y >= bottom
}

struct WatcherState {
    thread_id: u32,
    target_pid: u32,
    window_title: String,
    cached_hwnd: HWND,
    active: bool,
    pending_dismiss: bool,
    hook: HHOOK,
    on_outside_click: Box<dyn Fn() + Send + 'static>,
}

thread_local! {
    static WATCHER_STATE: RefCell<Option<WatcherState>> = const { RefCell::new(None) };
}

/// Handle controlling the dedicated on-demand Win32 `WH_MOUSE_LL` outside-click watcher thread.
pub struct WindowsOutsideWatcher {
    thread_id: u32,
}

impl WindowsOutsideWatcher {
    /// Spawns the dormant watcher thread targeting visible windows of this process named `window_title`.
    ///
    /// # Errors
    /// Returns [`PlatformError::WindowsApi`] if the watcher thread fails to start.
    pub fn spawn(
        window_title: impl Into<String>,
        on_outside_click: impl Fn() + Send + 'static,
    ) -> Result<Self, PlatformError> {
        let title = window_title.into();
        let target_pid = std::process::id();
        let (ready_tx, ready_rx) = mpsc::channel::<u32>();

        thread::Builder::new()
            .name("bargain-win32-outside".into())
            .spawn(move || {
                // SAFETY: Returns the calling OS thread ID with no preconditions.
                let thread_id = unsafe { GetCurrentThreadId() };
                let mut msg = zero_msg();
                // SAFETY: Calling `PeekMessageW` forces Win32 to create this thread's message
                // queue before returning `thread_id`, preventing early `PostThreadMessageW` loss.
                unsafe {
                    let _ = PeekMessageW(&raw mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
                }

                WATCHER_STATE.with(|slot| {
                    *slot.borrow_mut() = Some(WatcherState {
                        thread_id,
                        target_pid,
                        window_title: title,
                        cached_hwnd: ptr::null_mut(),
                        active: false,
                        pending_dismiss: false,
                        hook: ptr::null_mut(),
                        on_outside_click: Box::new(on_outside_click),
                    });
                });
                let _ = ready_tx.send(thread_id);

                // SAFETY: Standard Win32 message pump required for `WH_MOUSE_LL` dispatch.
                while unsafe { GetMessageW(&raw mut msg, ptr::null_mut(), 0, 0) } > 0 {
                    match msg.message {
                        WM_APP_SET_ACTIVE => handle_set_active(msg.wParam != 0),
                        WM_APP_OUTSIDE_CLICK => handle_outside_click_message(),
                        _ => {}
                    }
                }

                cleanup_watcher_thread();
            })
            .map_err(|err| PlatformError::WindowsApi(format!("spawn outside watcher: {err}")))?;

        match ready_rx.recv() {
            Ok(thread_id) => Ok(Self { thread_id }),
            Err(_) => Err(PlatformError::WindowsApi(
                "outside watcher thread exited before initialization".into(),
            )),
        }
    }

    /// Enables or disables the `WH_MOUSE_LL` hook asynchronously.
    pub fn set_active(&self, active: bool) {
        if self.thread_id != 0 {
            // SAFETY: `thread_id` belongs to the live watcher thread running `GetMessageW`.
            unsafe {
                let _ =
                    PostThreadMessageW(self.thread_id, WM_APP_SET_ACTIVE, usize::from(active), 0);
            }
        }
    }
}

impl Drop for WindowsOutsideWatcher {
    fn drop(&mut self) {
        if self.thread_id != 0 {
            // SAFETY: `thread_id` belongs to the watcher thread running `GetMessageW`.
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
        }
    }
}

const fn zero_msg() -> MSG {
    MSG {
        hwnd: ptr::null_mut(),
        message: 0,
        wParam: 0,
        lParam: 0,
        time: 0,
        pt: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 },
    }
}

fn handle_set_active(active: bool) {
    WATCHER_STATE.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        state.active = active;
        state.pending_dismiss = false;
        if active {
            if state.hook.is_null() {
                // SAFETY: `ll_mouse_proc` uses `"system"` ABI and touches only `WATCHER_STATE`
                // initialized on this thread.
                let hook = unsafe {
                    SetWindowsHookExW(WH_MOUSE_LL, Some(ll_mouse_proc), ptr::null_mut(), 0)
                };
                if hook.is_null() {
                    eprintln!("bargain_poe2 outside watcher warning: SetWindowsHookExW failed");
                    state.active = false;
                } else {
                    state.hook = hook;
                }
            }
        } else if !state.hook.is_null() {
            // SAFETY: Unhooks the `WH_MOUSE_LL` handle installed on this thread.
            unsafe {
                let _ = UnhookWindowsHookEx(state.hook);
            }
            state.hook = ptr::null_mut();
        }
    });
}

fn handle_outside_click_message() {
    let should_fire = WATCHER_STATE.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return false;
        };
        state.pending_dismiss = false;
        state.active
    });
    if !should_fire {
        return;
    }
    WATCHER_STATE.with(|slot| {
        if let Some(state) = slot.borrow().as_ref() {
            (state.on_outside_click)();
        }
    });
}

fn cleanup_watcher_thread() {
    WATCHER_STATE.with(|slot| {
        if let Some(state) = slot.borrow_mut().take()
            && !state.hook.is_null()
        {
            // SAFETY: Unhooks the `WH_MOUSE_LL` handle installed on this thread before exit.
            unsafe {
                let _ = UnhookWindowsHookEx(state.hook);
            }
        }
    });
}

fn window_matches_target(hwnd: HWND, target_pid: u32, target_title: &str) -> bool {
    if hwnd.is_null() {
        return false;
    }
    // SAFETY: `IsWindow` and `IsWindowVisible` accept any `HWND` safely.
    if unsafe { IsWindow(hwnd) } == 0 || unsafe { IsWindowVisible(hwnd) } == 0 {
        return false;
    }
    let mut pid: u32 = 0;
    // SAFETY: `hwnd` is verified valid and `pid` is a stack slot.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, &raw mut pid);
    }
    if pid != target_pid {
        return false;
    }
    let mut buf = [0u16; 256];
    // SAFETY: `hwnd` is verified valid and `buf` is a writable UTF-16 slice.
    let len = unsafe {
        GetWindowTextW(
            hwnd,
            buf.as_mut_ptr(),
            i32::try_from(buf.len()).unwrap_or(256),
        )
    };
    if len <= 0 {
        return false;
    }
    let used = usize::try_from(len).unwrap_or(0).min(buf.len());
    String::from_utf16_lossy(&buf[..used]) == target_title
}

struct EnumTarget<'a> {
    pid: u32,
    title: &'a str,
    found: HWND,
}

unsafe extern "system" fn enum_overlay_proc(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    // SAFETY: `lparam` points to the live `EnumTarget` borrowed during synchronous `EnumWindows`.
    let target = unsafe { &mut *(lparam as *mut EnumTarget<'_>) };
    if window_matches_target(hwnd, target.pid, target.title) {
        target.found = hwnd;
        return 0;
    }
    1
}

fn resolve_overlay_hwnd(state: &mut WatcherState) -> HWND {
    if window_matches_target(state.cached_hwnd, state.target_pid, &state.window_title) {
        return state.cached_hwnd;
    }
    let mut target = EnumTarget {
        pid: state.target_pid,
        title: &state.window_title,
        found: ptr::null_mut(),
    };
    // SAFETY: `target` stays alive for the synchronous duration of `EnumWindows`.
    unsafe {
        let _ = EnumWindows(Some(enum_overlay_proc), (&raw mut target) as LPARAM);
    }
    state.cached_hwnd = target.found;
    target.found
}

unsafe extern "system" fn ll_mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let is_action = i32::try_from(HC_ACTION).is_ok_and(|a| code == a);
    let msg = u32::try_from(wparam).unwrap_or(0);
    if is_action && lparam != 0 && is_mouse_button_down_message(msg) {
        // SAFETY: Windows passes a valid `MSLLHOOKSTRUCT` pointer when `code == HC_ACTION`.
        let ms = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if (ms.flags & LLMHF_INJECTED) == 0 {
            WATCHER_STATE.with(|slot| {
                let mut borrow = slot.borrow_mut();
                let Some(state) = borrow.as_mut() else {
                    return;
                };
                if !state.active || state.pending_dismiss {
                    return;
                }
                let hwnd = resolve_overlay_hwnd(state);
                if hwnd.is_null() {
                    return;
                }
                let mut rect = RECT {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                // SAFETY: `hwnd` is a verified visible window handle and `rect` is writable.
                if unsafe { GetWindowRect(hwnd, &raw mut rect) } != 0
                    && point_outside_rect(
                        ms.pt.x,
                        ms.pt.y,
                        rect.left,
                        rect.top,
                        rect.right,
                        rect.bottom,
                    )
                {
                    state.pending_dismiss = true;
                    // SAFETY: Posts asynchronously to our own thread so dismissal runs outside
                    // the low-level hook callback.
                    unsafe {
                        let _ = PostThreadMessageW(state.thread_id, WM_APP_OUTSIDE_CLICK, 0, 0);
                    }
                }
            });
        }
    }
    // SAFETY: Never swallow user clicks; always forward to the next hook in the chain.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONUP,
    };

    #[test]
    fn mouse_down_filter_accepts_only_button_presses() {
        assert!(is_mouse_button_down_message(WM_LBUTTONDOWN));
        assert!(is_mouse_button_down_message(WM_RBUTTONDOWN));
        assert!(is_mouse_button_down_message(WM_MBUTTONDOWN));
        assert!(is_mouse_button_down_message(WM_XBUTTONDOWN));
        assert!(!is_mouse_button_down_message(WM_MOUSEMOVE));
        assert!(!is_mouse_button_down_message(WM_LBUTTONUP));
        assert!(!is_mouse_button_down_message(WM_RBUTTONUP));
        assert!(!is_mouse_button_down_message(WM_MOUSEWHEEL));
    }

    #[test]
    fn point_outside_rect_handles_edges_negative_monitors_and_empty_rects() {
        // Interior and inclusive top-left edge.
        assert!(!point_outside_rect(150, 250, 100, 200, 740, 880));
        assert!(!point_outside_rect(100, 200, 100, 200, 740, 880));
        // Exclusive right/bottom edges count as outside.
        assert!(point_outside_rect(740, 250, 100, 200, 740, 880));
        assert!(point_outside_rect(150, 880, 100, 200, 740, 880));
        // Outside on all four sides.
        assert!(point_outside_rect(99, 250, 100, 200, 740, 880));
        assert!(point_outside_rect(741, 250, 100, 200, 740, 880));
        assert!(point_outside_rect(150, 199, 100, 200, 740, 880));
        assert!(point_outside_rect(150, 881, 100, 200, 740, 880));
        // Secondary monitor with negative coordinates.
        assert!(!point_outside_rect(-1200, 100, -1500, 50, -860, 730));
        assert!(point_outside_rect(-800, 100, -1500, 50, -860, 730));
        // Degenerate/empty/inverted rects never trigger dismissal.
        assert!(!point_outside_rect(0, 0, 100, 200, 100, 880));
        assert!(!point_outside_rect(0, 0, 100, 200, 740, 200));
        assert!(!point_outside_rect(0, 0, 740, 200, 100, 880));
    }
}
