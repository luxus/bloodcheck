//! Unix domain socket trigger server and client for Hyprland `bind` integration.

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::PlatformError;
use crate::settings::is_valid_macro_id;

const SOCKET_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_LINE_BYTES: u64 = 256;

/// Commands accepted over the local `bargain_poe2` trigger socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TriggerCommand {
    PriceCheck,
    PriceCheckHold,
    PriceCheckHoldRelease,
    PriceCheckLocked,
    ChatCommand(String),
    RegexHotkey(String),
    ToggleOverlay,
    ItemSearch,
    Settings,
    ReloadCredentials,
    Ping,
    Quit,
}

impl TriggerCommand {
    /// Parses a CLI or socket command string.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if let Some(id) = trimmed.strip_prefix("chat:") {
            return is_valid_macro_id(id).then(|| Self::ChatCommand(id.to_owned()));
        }
        if let Some(id) = trimmed.strip_prefix("regex:") {
            return is_valid_macro_id(id).then(|| Self::RegexHotkey(id.to_owned()));
        }
        match trimmed {
            "price-check" => Some(Self::PriceCheck),
            "price-check-hold" => Some(Self::PriceCheckHold),
            "price-check-hold-release" => Some(Self::PriceCheckHoldRelease),
            "price-check-locked" => Some(Self::PriceCheckLocked),
            "toggle" => Some(Self::ToggleOverlay),
            "item-search" => Some(Self::ItemSearch),
            "settings" => Some(Self::Settings),
            "reload-credentials" => Some(Self::ReloadCredentials),
            "ping" => Some(Self::Ping),
            "quit" => Some(Self::Quit),
            _ => None,
        }
    }

    /// Wire representation written over the Unix socket.
    #[must_use]
    pub fn as_wire(&self) -> String {
        match self {
            Self::PriceCheck => "price-check".to_owned(),
            Self::PriceCheckHold => "price-check-hold".to_owned(),
            Self::PriceCheckHoldRelease => "price-check-hold-release".to_owned(),
            Self::PriceCheckLocked => "price-check-locked".to_owned(),
            Self::ChatCommand(id) => format!("chat:{id}"),
            Self::RegexHotkey(id) => format!("regex:{id}"),
            Self::ToggleOverlay => "toggle".to_owned(),
            Self::ItemSearch => "item-search".to_owned(),
            Self::Settings => "settings".to_owned(),
            Self::ReloadCredentials => "reload-credentials".to_owned(),
            Self::Ping => "ping".to_owned(),
            Self::Quit => "quit".to_owned(),
        }
    }
}

/// Resolves the default trigger socket path under `XDG_RUNTIME_DIR`.
///
/// # Errors
/// Returns [`PlatformError::IpcSocket`] if `XDG_RUNTIME_DIR` is unset.
pub fn default_socket_path() -> Result<PathBuf, PlatformError> {
    let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
        .ok_or_else(|| PlatformError::IpcSocket("XDG_RUNTIME_DIR is unset".into()))?;
    Ok(PathBuf::from(runtime_dir).join("bargain_poe2.sock"))
}

/// Local Unix socket server owned by the running `bargain_poe2` daemon.
pub struct TriggerServer {
    path: PathBuf,
    listener: UnixListener,
}

impl TriggerServer {
    /// Binds the default trigger socket under `XDG_RUNTIME_DIR`.
    ///
    /// # Errors
    /// Returns [`PlatformError::IpcSocket`] if another daemon is already listening
    /// or binding fails.
    pub fn bind() -> Result<Self, PlatformError> {
        let path = default_socket_path()?;
        Self::bind_at(path)
    }

    /// Binds a trigger socket at `path` with `0600` permissions, removing a stale
    /// socket file only if no live server responds.
    ///
    /// # Errors
    /// Returns [`PlatformError::IpcSocket`] if another daemon is already listening
    /// or filesystem operations fail.
    pub fn bind_at(path: impl Into<PathBuf>) -> Result<Self, PlatformError> {
        let path = path.into();
        if path.exists() {
            match UnixStream::connect(&path) {
                Ok(mut stream) => {
                    let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));
                    let _ = stream.write_all(b"ping\n");
                    return Err(PlatformError::IpcSocket(format!(
                        "daemon already listening at {}",
                        path.display()
                    )));
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        ErrorKind::ConnectionRefused | ErrorKind::NotFound
                    ) =>
                {
                    let _ = fs::remove_file(&path);
                }
                Err(err) => {
                    return Err(PlatformError::IpcSocket(format!(
                        "check existing socket {}: {err}",
                        path.display()
                    )));
                }
            }
        }

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| PlatformError::IpcSocket(format!("create parent dir: {err}")))?;
        }

        let listener = UnixListener::bind(&path)
            .map_err(|err| PlatformError::IpcSocket(format!("bind {}: {err}", path.display())))?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .map_err(|err| PlatformError::IpcSocket(format!("chmod socket: {err}")))?;

        Ok(Self { path, listener })
    }

    /// Accepts one client command and sends the acknowledgement line.
    ///
    /// # Errors
    /// Returns [`PlatformError::IpcSocket`] on socket or framing errors.
    pub fn accept_command(&self) -> Result<TriggerCommand, PlatformError> {
        let (mut stream, _) = self
            .listener
            .accept()
            .map_err(|err| PlatformError::IpcSocket(format!("accept: {err}")))?;
        let _ = stream.set_read_timeout(Some(SOCKET_TIMEOUT));
        let _ = stream.set_write_timeout(Some(SOCKET_TIMEOUT));

        let mut line = String::new();
        let reader = BufReader::new(
            stream
                .try_clone()
                .map_err(|err| PlatformError::IpcSocket(format!("clone stream: {err}")))?,
        );
        reader
            .take(MAX_LINE_BYTES)
            .read_line(&mut line)
            .map_err(|err| PlatformError::IpcSocket(format!("read command: {err}")))?;

        let Some(cmd) = TriggerCommand::parse(&line) else {
            let _ = stream.write_all(b"err unknown command\n");
            return Err(PlatformError::IpcSocket(format!(
                "unknown trigger command: {}",
                line.trim()
            )));
        };

        let reply = if cmd == TriggerCommand::Ping {
            b"pong\n".as_slice()
        } else {
            b"ok\n".as_slice()
        };
        let _ = stream.write_all(reply);
        Ok(cmd)
    }

    /// Socket path this server listens on.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TriggerServer {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Sends a command to the default `bargain_poe2` daemon socket.
///
/// # Errors
/// Returns [`PlatformError::IpcSocket`] or [`PlatformError::Timeout`].
pub fn send_trigger(cmd: &TriggerCommand) -> Result<String, PlatformError> {
    let path = default_socket_path()?;
    send_trigger_at(&path, cmd)
}

/// Sends a command to the daemon socket at `path` and returns the trimmed reply.
///
/// # Errors
/// Returns [`PlatformError::IpcSocket`] or [`PlatformError::Timeout`].
pub fn send_trigger_at(path: &Path, cmd: &TriggerCommand) -> Result<String, PlatformError> {
    let mut stream = UnixStream::connect(path)
        .map_err(|err| PlatformError::IpcSocket(format!("connect {}: {err}", path.display())))?;
    stream
        .set_read_timeout(Some(SOCKET_TIMEOUT))
        .map_err(|err| PlatformError::IpcSocket(err.to_string()))?;
    stream
        .set_write_timeout(Some(SOCKET_TIMEOUT))
        .map_err(|err| PlatformError::IpcSocket(err.to_string()))?;

    let payload = format!("{}\n", cmd.as_wire());
    stream
        .write_all(payload.as_bytes())
        .map_err(|err| PlatformError::IpcSocket(format!("write command: {err}")))?;

    let mut reply = String::new();
    stream
        .take(MAX_LINE_BYTES)
        .read_to_string(&mut reply)
        .map_err(|err| {
            if matches!(err.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) {
                PlatformError::Timeout
            } else {
                PlatformError::IpcSocket(format!("read reply: {err}"))
            }
        })?;
    Ok(reply.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn socket_round_trip_handles_ping_and_price_check() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("trigger.sock");
        let server = TriggerServer::bind_at(&sock).unwrap();

        let mode = fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let handle = thread::spawn(move || {
            let first = server.accept_command().unwrap();
            let second = server.accept_command().unwrap();
            (first, second)
        });

        assert_eq!(
            send_trigger_at(&sock, &TriggerCommand::Ping).unwrap(),
            "pong"
        );
        assert_eq!(
            send_trigger_at(&sock, &TriggerCommand::PriceCheck).unwrap(),
            "ok"
        );
        assert_eq!(
            handle.join().unwrap(),
            (TriggerCommand::Ping, TriggerCommand::PriceCheck)
        );
    }

    #[test]
    fn refuses_unknown_command_string() {
        assert_eq!(TriggerCommand::parse("invalid"), None);
        assert_eq!(
            TriggerCommand::parse("price-check\n"),
            Some(TriggerCommand::PriceCheck)
        );
        assert_eq!(
            TriggerCommand::parse("settings"),
            Some(TriggerCommand::Settings)
        );
        assert_eq!(TriggerCommand::Settings.as_wire(), "settings");
        for (wire, expected) in [
            ("price-check-hold", TriggerCommand::PriceCheckHold),
            (
                "price-check-hold-release",
                TriggerCommand::PriceCheckHoldRelease,
            ),
            ("price-check-locked", TriggerCommand::PriceCheckLocked),
            ("item-search", TriggerCommand::ItemSearch),
            ("reload-credentials", TriggerCommand::ReloadCredentials),
            (
                "chat:hideout",
                TriggerCommand::ChatCommand("hideout".into()),
            ),
            ("regex:maps_1", TriggerCommand::RegexHotkey("maps_1".into())),
        ] {
            assert_eq!(TriggerCommand::parse(wire), Some(expected.clone()));
            assert_eq!(expected.as_wire(), wire);
        }
        assert_eq!(TriggerCommand::parse("chat:"), None);
        assert_eq!(TriggerCommand::parse("chat:../evil"), None);
        assert_eq!(TriggerCommand::parse("regex:a;b"), None);
        assert_eq!(
            TriggerCommand::parse(&format!("chat:{}", "a".repeat(49))),
            None
        );
    }

    #[test]
    fn bind_at_refuses_live_server_and_probes_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("trigger.sock");
        let server = TriggerServer::bind_at(&sock).unwrap();

        let handle = thread::spawn(move || server.accept_command());
        let Err(err) = TriggerServer::bind_at(&sock) else {
            panic!("expected bind_at to refuse a live server");
        };
        assert!(err.to_string().contains("already listening"));
        assert_eq!(handle.join().unwrap().unwrap(), TriggerCommand::Ping);
    }
}
