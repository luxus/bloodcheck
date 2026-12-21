//! Nested Gamescope inner XWayland clipboard backend using `x11rb`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use x11rb::COPY_DEPTH_FROM_PARENT;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt, CreateWindowAux, EventMask, PropMode, SELECTION_NOTIFY_EVENT,
    SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::clipboard::ClipboardBackend;
use crate::error::PlatformError;

const X11_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_CLIPBOARD_BYTES: usize = 256 * 1024;

struct SelectionOwner {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for SelectionOwner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Nested Gamescope inner XWayland clipboard backend using `x11rb`.
pub struct X11Clipboard {
    display: String,
    owner: Option<SelectionOwner>,
}

impl X11Clipboard {
    /// Creates a clipboard bridge targeting the given X11 `DISPLAY` (e.g. `:1`).
    #[must_use]
    pub fn new(display: impl Into<String>) -> Self {
        Self {
            display: display.into(),
            owner: None,
        }
    }

    /// Reads the `CLIPBOARD` selection as `UTF8_STRING` (falling back to `STRING`).
    fn read_selection(&self) -> Result<Option<String>, PlatformError> {
        let (conn, screen_num) = RustConnection::connect(Some(&self.display)).map_err(|err| {
            PlatformError::GamescopeBridge(format!("connect {}: {err}", self.display))
        })?;
        let screen = conn
            .setup()
            .roots
            .get(screen_num)
            .ok_or_else(|| PlatformError::GamescopeBridge("missing X11 screen".into()))?;
        let root = screen.root;

        let clipboard_atom = intern_atom(&conn, b"CLIPBOARD")?;
        let utf8_atom = intern_atom(&conn, b"UTF8_STRING")?;
        let property_atom = intern_atom(&conn, b"BARGAIN_CLIP_DATA")?;

        let win = conn
            .generate_id()
            .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;
        conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            win,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;

        let result = request_selection_text(&conn, win, clipboard_atom, utf8_atom, property_atom)
            .or_else(|_| {
                request_selection_text(
                    &conn,
                    win,
                    clipboard_atom,
                    AtomEnum::STRING.into(),
                    property_atom,
                )
            });

        let _ = conn.destroy_window(win);
        let _ = conn.flush();
        result
    }
}

impl ClipboardBackend for X11Clipboard {
    fn write_text(&mut self, text: &str) -> Result<(), PlatformError> {
        self.owner = None;
        let payload = text.as_bytes().to_vec();
        let display = self.display.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);

        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let handle = thread::Builder::new()
            .name("bargain-x11-selection".into())
            .spawn(move || {
                let outcome = run_selection_owner(&display, &payload, &thread_stop, &ready_tx);
                if let Err(err) = outcome {
                    let _ = ready_tx.send(Err(err));
                }
            })
            .map_err(|err| PlatformError::GamescopeBridge(format!("spawn owner: {err}")))?;

        match ready_rx.recv_timeout(X11_TIMEOUT) {
            Ok(Ok(())) => {
                self.owner = Some(SelectionOwner {
                    stop,
                    handle: Some(handle),
                });
                Ok(())
            }
            Ok(Err(err)) => Err(err),
            Err(_) => {
                stop.store(true, Ordering::Release);
                Err(PlatformError::Timeout)
            }
        }
    }

    fn read_text(&mut self) -> Result<Option<String>, PlatformError> {
        self.read_selection()
    }
}

fn intern_atom(conn: &RustConnection, name: &[u8]) -> Result<Atom, PlatformError> {
    conn.intern_atom(false, name)
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?
        .reply()
        .map(|reply| reply.atom)
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))
}

fn request_selection_text(
    conn: &RustConnection,
    win: Window,
    selection: Atom,
    target: Atom,
    property: Atom,
) -> Result<Option<String>, PlatformError> {
    conn.convert_selection(win, selection, target, property, x11rb::CURRENT_TIME)
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;
    conn.flush()
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;

    let deadline = Instant::now() + X11_TIMEOUT;
    loop {
        if let Some(event) = conn
            .poll_for_event()
            .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?
        {
            if let Event::SelectionNotify(notify) = event {
                return read_notified_property(conn, win, notify, property);
            }
            continue;
        }
        if Instant::now() >= deadline {
            return Err(PlatformError::Timeout);
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn read_notified_property(
    conn: &RustConnection,
    win: Window,
    notify: SelectionNotifyEvent,
    expected_property: Atom,
) -> Result<Option<String>, PlatformError> {
    if notify.property == x11rb::NONE || notify.property != expected_property {
        return Ok(None);
    }
    let max_u32_words = u32::try_from(MAX_CLIPBOARD_BYTES / 4 + 1).unwrap_or(u32::MAX);
    let reply = conn
        .get_property(
            true,
            win,
            expected_property,
            AtomEnum::ANY,
            0,
            max_u32_words,
        )
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?
        .reply()
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;

    if reply.bytes_after > 0 || reply.value.len() > MAX_CLIPBOARD_BYTES {
        return Err(PlatformError::GamescopeBridge(format!(
            "clipboard exceeded {MAX_CLIPBOARD_BYTES} byte limit"
        )));
    }
    let text = String::from_utf8(reply.value)
        .map_err(|err| PlatformError::GamescopeBridge(format!("non-UTF-8 clipboard: {err}")))?;
    Ok(Some(text))
}

fn run_selection_owner(
    display: &str,
    payload: &[u8],
    stop: &AtomicBool,
    ready_tx: &std::sync::mpsc::Sender<Result<(), PlatformError>>,
) -> Result<(), PlatformError> {
    let (conn, screen_num) = RustConnection::connect(Some(display))
        .map_err(|err| PlatformError::GamescopeBridge(format!("connect {display}: {err}")))?;
    let screen = conn
        .setup()
        .roots
        .get(screen_num)
        .ok_or_else(|| PlatformError::GamescopeBridge("missing X11 screen".into()))?;
    let root = screen.root;

    let clipboard_atom = intern_atom(&conn, b"CLIPBOARD")?;
    let targets_atom = intern_atom(&conn, b"TARGETS")?;
    let utf8_atom = intern_atom(&conn, b"UTF8_STRING")?;
    let string_atom: Atom = AtomEnum::STRING.into();

    let win = conn
        .generate_id()
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        win,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new(),
    )
    .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;
    conn.set_selection_owner(win, clipboard_atom, x11rb::CURRENT_TIME)
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;
    conn.flush()
        .map_err(|err| PlatformError::GamescopeBridge(err.to_string()))?;

    let _ = ready_tx.send(Ok(()));

    while !stop.load(Ordering::Acquire) {
        match conn.poll_for_event() {
            Ok(Some(Event::SelectionRequest(req))) => {
                handle_selection_request(&conn, req, targets_atom, utf8_atom, string_atom, payload);
            }
            Ok(Some(Event::SelectionClear(_))) | Err(_) => break,
            Ok(Some(_)) => {}
            Ok(None) => thread::sleep(Duration::from_millis(5)),
        }
    }

    let _ = conn.destroy_window(win);
    let _ = conn.flush();
    Ok(())
}

fn handle_selection_request(
    conn: &RustConnection,
    req: SelectionRequestEvent,
    targets_atom: Atom,
    utf8_atom: Atom,
    string_atom: Atom,
    payload: &[u8],
) {
    let property = if req.property == x11rb::NONE {
        req.target
    } else {
        req.property
    };
    let mut notify_property = x11rb::NONE;

    if req.target == targets_atom {
        let supported = [targets_atom, utf8_atom, string_atom];
        if conn
            .change_property32(
                PropMode::REPLACE,
                req.requestor,
                property,
                AtomEnum::ATOM,
                &supported,
            )
            .is_ok()
        {
            notify_property = property;
        }
    } else if (req.target == utf8_atom || req.target == string_atom)
        && conn
            .change_property(
                PropMode::REPLACE,
                req.requestor,
                property,
                req.target,
                8,
                u32::try_from(payload.len()).unwrap_or(0),
                payload,
            )
            .is_ok()
    {
        notify_property = property;
    }

    let notify = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: req.time,
        requestor: req.requestor,
        selection: req.selection,
        target: req.target,
        property: notify_property,
    };
    let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
    let _ = conn.flush();
}
