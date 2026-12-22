//! Local Windows Named Pipe IPC trigger server and client (`\\.\pipe\bargain_poe2_ipc`).

use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    FlushFileBuffers, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use crate::error::PlatformError;
use crate::ipc_types::TriggerCommand;

/// Named pipe endpoint for local CLI and Chrome Native Messaging triggers on Windows.
pub const PIPE_NAME: &str = r"\\.\pipe\bargain_poe2_ipc";
const MAX_LINE_BYTES: usize = 256;

/// Local Windows Named Pipe server owned by the running `bargain_poe2` daemon.
pub struct TriggerServer {
    pipe_name_utf16: Vec<u16>,
}

impl TriggerServer {
    /// Verifies no existing daemon is listening on [`PIPE_NAME`] and returns a server handle.
    ///
    /// # Errors
    /// Returns [`PlatformError::IpcSocket`] if another daemon is already listening.
    pub fn bind() -> Result<Self, PlatformError> {
        if send_trigger(&TriggerCommand::Ping).is_ok() {
            return Err(PlatformError::IpcSocket(format!(
                "another bargain_poe2 daemon is already listening at {PIPE_NAME}"
            )));
        }
        let pipe_name_utf16: Vec<u16> =
            PIPE_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        Ok(Self { pipe_name_utf16 })
    }

    /// Blocks until a client connects, reads one command line, replies `"ok\n"`, and disconnects.
    ///
    /// # Errors
    /// Returns [`PlatformError::IpcSocket`] on pipe creation, connection, or malformed command.
    pub fn accept_command(&self) -> Result<TriggerCommand, PlatformError> {
        // SAFETY: `pipe_name_utf16` is NUL-terminated and all numeric flags match Win32 constants.
        let handle = unsafe {
            CreateNamedPipeW(
                self.pipe_name_utf16.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                512,
                512,
                0,
                ptr::null(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(PlatformError::IpcSocket("CreateNamedPipeW failed".into()));
        }

        // SAFETY: `handle` is a valid named pipe handle owned by this call.
        let connected = unsafe { ConnectNamedPipe(handle, ptr::null_mut()) };
        if connected == 0 {
            // SAFETY: Reads thread error immediately after `ConnectNamedPipe`.
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_CONNECTED {
                // SAFETY: Closes the handle before returning error.
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return Err(PlatformError::IpcSocket(format!(
                    "ConnectNamedPipe failed (error {err})"
                )));
            }
        }

        let mut buf = [0u8; MAX_LINE_BYTES];
        let mut bytes_read: u32 = 0;
        // SAFETY: `handle` is connected and `buf` holds `MAX_LINE_BYTES` writable bytes.
        let read_ok = unsafe {
            ReadFile(
                handle,
                buf.as_mut_ptr(),
                u32::try_from(buf.len()).unwrap_or(256),
                &raw mut bytes_read,
                ptr::null_mut(),
            )
        };
        let len = usize::try_from(bytes_read).unwrap_or(0).min(buf.len());
        let cmd = if read_ok != 0 && len > 0 {
            let line = String::from_utf8_lossy(&buf[..len]);
            TriggerCommand::parse(&line).ok_or_else(|| {
                PlatformError::IpcSocket(format!("unknown command: {}", line.trim()))
            })
        } else {
            Err(PlatformError::IpcSocket("empty pipe read".into()))
        };

        let reply: &[u8] = if cmd.is_ok() { b"ok\n" } else { b"err\n" };
        let mut written: u32 = 0;
        // SAFETY: Writes a short static reply buffer to the connected pipe handle.
        unsafe {
            let _ = WriteFile(
                handle,
                reply.as_ptr(),
                u32::try_from(reply.len()).unwrap_or(0),
                &raw mut written,
                ptr::null_mut(),
            );
            let _ = FlushFileBuffers(handle);
            let _ = DisconnectNamedPipe(handle);
            let _ = CloseHandle(handle);
        }

        cmd
    }
}

/// Sends a single [`TriggerCommand`] to the running daemon over [`PIPE_NAME`].
///
/// # Errors
/// Returns [`PlatformError::IpcSocket`] if opening, writing, or reading the pipe fails.
pub fn send_trigger(command: &TriggerCommand) -> Result<String, PlatformError> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .open(PIPE_NAME)
        .map_err(|err| PlatformError::IpcSocket(format!("open {PIPE_NAME}: {err}")))?;
    let wire = format!("{}\n", command.as_wire());
    pipe.write_all(wire.as_bytes())
        .map_err(|err| PlatformError::IpcSocket(format!("write pipe: {err}")))?;
    pipe.flush()
        .map_err(|err| PlatformError::IpcSocket(format!("flush pipe: {err}")))?;

    let mut reader = BufReader::new(pipe);
    let mut reply = String::new();
    reader
        .read_line(&mut reply)
        .map_err(|err| PlatformError::IpcSocket(format!("read pipe reply: {err}")))?;
    Ok(reply.trim().to_owned())
}
