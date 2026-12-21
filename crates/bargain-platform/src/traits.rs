//! Platform-neutral geometry and backend traits decoupling `bargain-overlay` from OS details.

use crate::clipboard::ClipboardTarget;
use crate::error::PlatformError;
use crate::settings::AppSettings;

/// Monitor-local logical rectangle for overlay placement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverlayRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Resolved active-window focus, clipboard bridge target, and placement rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusContext {
    pub label: String,
    pub target: ClipboardTarget,
    pub rect: OverlayRect,
    pub focused: bool,
    pub active_class: String,
}

/// Synthetic keyboard chord injector (`uinput` on Linux, `SendInput` on Windows).
pub trait InputInjector {
    /// Physical modifier key type held by the active OS backend.
    type Modifier;
    /// Timing configuration type consumed by the active OS backend.
    type Timing: Copy;

    /// Emits a modifier-clean `Ctrl+C`.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    fn send_copy(
        &mut self,
        held_modifiers: &[Self::Modifier],
        timing: Self::Timing,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError>;

    /// Emits a modifier-clean `Ctrl+Alt+C` to include advanced mod roll ranges.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    fn send_advanced_copy(
        &mut self,
        held_modifiers: &[Self::Modifier],
        timing: Self::Timing,
        restore_modifiers: bool,
    ) -> Result<(), PlatformError>;

    /// Emits a modifier-clean `Ctrl+V` into the focused window.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    fn send_paste(
        &mut self,
        held_modifiers: &[Self::Modifier],
        timing: Self::Timing,
    ) -> Result<(), PlatformError>;

    /// Emits `Enter`, `Ctrl+V`, and optionally `Enter` for an in-game chat command.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if injection fails.
    fn send_chat_command(
        &mut self,
        held_modifiers: &[Self::Modifier],
        submit: bool,
        timing: Self::Timing,
    ) -> Result<(), PlatformError>;
}

/// Dynamic global shortcut manager (Hyprland IPC on Linux, `RegisterHotKey` on Windows).
pub trait HotkeyBackend {
    /// Replaces all global binds owned by `bargain_poe2` from `settings`.
    ///
    /// # Errors
    /// Returns [`PlatformError`] if registering any shortcut fails.
    fn apply_settings(&mut self, settings: &AppSettings) -> Result<usize, PlatformError>;

    /// Removes every shortcut previously registered by this backend (best-effort).
    fn unbind_all(&mut self);
}

/// Queries the active window, PoE 2 focus state, clipboard target, and overlay placement.
pub trait FocusProvider {
    /// Resolves the current focus context, optionally informed by `Client.txt` focus events.
    fn resolve_focus(&self, poe2_log_focused: Option<bool>) -> FocusContext;
}
