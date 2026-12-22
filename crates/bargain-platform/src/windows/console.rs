//! Optional Win32 console attach/allocate helpers for GUI-subsystem release builds.

use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AllocConsole, AttachConsole};

/// Attaches to the parent process's console when invoked from a terminal.
#[must_use]
pub fn attach_parent_console() -> bool {
    // SAFETY: `AttachConsole(ATTACH_PARENT_PROCESS)` takes a constant flag and has no pointer preconditions.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

/// Ensures a console window exists for explicit debug output (`--console`).
pub fn ensure_debug_console() {
    if attach_parent_console() {
        return;
    }
    // SAFETY: `AllocConsole` allocates a fresh console if none is attached.
    unsafe {
        let _ = AllocConsole();
    }
}
