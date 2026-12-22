//! Cross-platform clipboard traits, sentinel copy logic, and system clipboard backend (`arboard`).

use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use arboard::Clipboard;

use crate::error::PlatformError;

/// Which clipboard backend should be used for copying the hovered item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardTarget {
    /// Host Wayland compositor clipboard via `wayland-data-control`.
    HostWayland,
    /// Native Windows clipboard via `arboard`.
    Windows,
    /// Nested Gamescope inner XWayland clipboard reached via `DISPLAY`.
    GamescopeX11 { display: String },
}

/// Abstract clipboard read/write seam so sentinel logic is testable hermetically.
pub trait ClipboardBackend {
    /// Replaces the clipboard contents with `text`.
    ///
    /// # Errors
    /// Returns a [`PlatformError`] if the backend cannot write text.
    fn write_text(&mut self, text: &str) -> Result<(), PlatformError>;

    /// Reads the current clipboard text, returning `Ok(None)` when empty or non-text.
    ///
    /// # Errors
    /// Returns a [`PlatformError`] if the backend cannot read text.
    fn read_text(&mut self) -> Result<Option<String>, PlatformError>;
}

/// Host system clipboard backend using `arboard` (`wayland-data-control` on Linux, native Win32 on Windows).
pub type SystemClipboard = WaylandClipboard;

/// Host Wayland / system clipboard backend using `arboard`.
pub struct WaylandClipboard {
    inner: Clipboard,
}

impl WaylandClipboard {
    /// Opens the host Wayland clipboard.
    ///
    /// # Errors
    /// Returns [`PlatformError::ClipboardUnavailable`] if `arboard` fails to initialise.
    pub fn new() -> Result<Self, PlatformError> {
        let inner =
            Clipboard::new().map_err(|err| PlatformError::ClipboardUnavailable(err.to_string()))?;
        Ok(Self { inner })
    }
}

impl ClipboardBackend for WaylandClipboard {
    fn write_text(&mut self, text: &str) -> Result<(), PlatformError> {
        self.inner
            .set_text(text.to_owned())
            .map_err(|err| PlatformError::ClipboardUnavailable(format!("write: {err}")))
    }

    fn read_text(&mut self) -> Result<Option<String>, PlatformError> {
        match self.inner.get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(err) => Err(PlatformError::ClipboardUnavailable(format!("read: {err}"))),
        }
    }
}

/// Result of a sentinel-guarded PoE 2 item copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopyOutcome {
    pub text: String,
    pub elapsed_ms: u128,
}

/// Builds a unique sentinel string written before sending `Ctrl+C`.
#[must_use]
pub fn make_sentinel(nonce: u64) -> String {
    format!("__BARGAIN_POE2_SENTINEL_{nonce}__")
}

/// Returns whether copied clipboard text resembles a PoE 2 item description.
#[must_use]
pub fn looks_like_poe2_item(text: &str) -> bool {
    text.contains("Item Class:") || text.contains("Rarity:")
}

/// Writes a sentinel, invokes `inject_copy`, polls until clipboard differs from
/// the sentinel, validates it looks like an item, and optionally restores the
/// previous clipboard text.
///
/// # Errors
/// Returns [`PlatformError::Timeout`] if the clipboard never changes,
/// [`PlatformError::NoItemCopied`] if it changed to non-item text, or any
/// backend/injection error.
pub fn copy_item_with_sentinel<B, F>(
    backend: &mut B,
    inject_copy: F,
    timeout: Duration,
    poll_interval: Duration,
    restore_previous: bool,
) -> Result<CopyOutcome, PlatformError>
where
    B: ClipboardBackend,
    F: FnOnce() -> Result<(), PlatformError>,
{
    let start = Instant::now();
    let previous = if restore_previous {
        backend.read_text().ok().flatten()
    } else {
        None
    };

    let nonce = u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    )
    .unwrap_or_default();
    let sentinel = make_sentinel(nonce);
    backend.write_text(&sentinel)?;

    inject_copy()?;

    let deadline = start + timeout;
    let outcome = loop {
        if let Some(current) = backend.read_text()?
            && current != sentinel
        {
            if looks_like_poe2_item(&current) {
                break Ok(CopyOutcome {
                    text: current,
                    elapsed_ms: start.elapsed().as_millis(),
                });
            }
            break Err(PlatformError::NoItemCopied);
        }

        if Instant::now() >= deadline {
            break Err(PlatformError::Timeout);
        }
        thread::sleep(poll_interval);
    };

    if let Some(prev) = previous {
        let _ = backend.write_text(&prev);
    }

    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct MockClipboard {
        writes: Vec<String>,
        reads: VecDeque<Option<String>>,
        current: Option<String>,
    }

    impl MockClipboard {
        fn new(initial: Option<&str>, reads: Vec<Option<&str>>) -> Self {
            Self {
                writes: Vec::new(),
                reads: reads.into_iter().map(|s| s.map(str::to_owned)).collect(),
                current: initial.map(str::to_owned),
            }
        }
    }

    impl ClipboardBackend for MockClipboard {
        fn write_text(&mut self, text: &str) -> Result<(), PlatformError> {
            self.writes.push(text.to_owned());
            self.current = Some(text.to_owned());
            Ok(())
        }

        fn read_text(&mut self) -> Result<Option<String>, PlatformError> {
            if let Some(next) = self.reads.pop_front() {
                self.current = next;
            }
            Ok(self.current.clone())
        }
    }

    #[test]
    fn sentinel_copy_waits_for_item_and_restores_previous() {
        let item = "Item Class: Rings\nRarity: Rare\n--------\nItem Level: 82";
        let mut mock =
            MockClipboard::new(Some("old text"), vec![Some("old text"), None, Some(item)]);
        let mut injected = false;
        let out = copy_item_with_sentinel(
            &mut mock,
            || {
                injected = true;
                Ok(())
            },
            Duration::from_millis(100),
            Duration::from_millis(1),
            true,
        )
        .unwrap();

        assert!(injected);
        assert_eq!(out.text, item);
        assert!(mock.writes[0].starts_with("__BARGAIN_POE2_SENTINEL_"));
        assert_eq!(mock.writes.last().map(String::as_str), Some("old text"));
    }

    #[test]
    fn refuses_non_item_text_honestly() {
        let mut mock = MockClipboard::new(None, vec![Some("hello world")]);
        let err = copy_item_with_sentinel(
            &mut mock,
            || Ok(()),
            Duration::from_millis(50),
            Duration::from_millis(1),
            false,
        )
        .unwrap_err();
        assert_eq!(err, PlatformError::NoItemCopied);
    }

    #[test]
    fn times_out_when_clipboard_stays_at_sentinel() {
        let mut mock = MockClipboard::new(None, vec![]);
        let err = copy_item_with_sentinel(
            &mut mock,
            || Ok(()),
            Duration::from_millis(15),
            Duration::from_millis(2),
            false,
        )
        .unwrap_err();
        assert_eq!(err, PlatformError::Timeout);
    }
}
