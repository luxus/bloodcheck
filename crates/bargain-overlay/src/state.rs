//! Explicit state machine types for the Phase 1 spike overlay.

use rune::{AppHandle, OverlayHandle, TextEdit};

use crate::worker::TriggerSource;

/// Explicit phase of the Phase 1 price-check spike popup.
#[derive(Clone, Debug)]
pub enum SpikePhase {
    Hidden,
    Copying {
        source: TriggerSource,
    },
    Showing {
        summary: String,
        raw_preview: String,
        sections_count: usize,
        latency_ms: u128,
        target_label: String,
    },
    GameNotFocused {
        active_class: String,
    },
    Error {
        message: String,
        latency_ms: u128,
    },
}

/// Top-level windowless app state holding the trigger queue sender.
pub struct AppState {
    pub trigger_tx: Option<std::sync::mpsc::Sender<crate::worker::WorkerCommand>>,
}

/// State owned by the transparent Wayland layer-shell overlay surface.
pub struct OverlayState {
    pub phase: SpikePhase,
    pub filter: TextEdit,
    pub keys_active: bool,
    pub app: AppHandle<AppState>,
    pub overlay: Option<OverlayHandle<Self>>,
}

impl OverlayState {
    /// Creates the initial hidden overlay state.
    #[must_use]
    pub fn new(app: AppHandle<AppState>, show_on_start: bool) -> Self {
        let phase = if show_on_start {
            SpikePhase::Showing {
                summary: "Spike ready — press hotkey or run `bargain_poe2 trigger price-check`"
                    .into(),
                raw_preview: "Click the filter field to test on-demand keyboard focus.".into(),
                sections_count: 0,
                latency_ms: 0,
                target_label: "HostWayland (idle)".into(),
            }
        } else {
            SpikePhase::Hidden
        };
        Self {
            phase,
            filter: TextEdit::new(""),
            keys_active: false,
            app,
            overlay: None,
        }
    }

    /// Releases keyboard focus if held and hides the overlay surface.
    pub fn dismiss(&mut self) {
        if let Some(handle) = &self.overlay {
            if self.keys_active {
                handle.release_keys();
                self.keys_active = false;
            }
            handle.hide();
        }
        self.phase = SpikePhase::Hidden;
    }

    /// Requests keyboard focus for interactive text input inside the overlay.
    pub fn request_keys(&mut self) {
        if let Some(handle) = &self.overlay {
            handle.request_keys();
            self.keys_active = true;
        }
    }

    /// Releases keyboard focus back to the underlying game window.
    pub fn release_keys(&mut self) {
        if let Some(handle) = &self.overlay {
            handle.release_keys();
            self.keys_active = false;
        }
    }
}
