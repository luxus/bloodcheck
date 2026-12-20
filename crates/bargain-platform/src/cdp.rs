//! Minimal loopback-only RFC 6455 WebSocket client for Chrome `DevTools` Protocol (CDP).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::error::PlatformError;

const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
const MAX_SKIPPED_EVENTS: usize = 256;
const FIXED_WS_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ==";

/// Parses Chromium's `DevToolsActivePort` file into `(port, ws_path)`.
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if the file format or path is invalid.
pub fn parse_devtools_active_port(contents: &str) -> Result<(u16, String), PlatformError> {
    let mut lines = contents.lines();
    let raw_port = lines
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PlatformError::SettingsIo("DevToolsActivePort missing port line".into()))?;
    let port = raw_port
        .parse::<u16>()
        .map_err(|_| PlatformError::SettingsIo(format!("invalid CDP port `{raw_port}`")))?;
    if port == 0 {
        return Err(PlatformError::SettingsIo(
            "CDP port must be non-zero".into(),
        ));
    }

    let ws_path = lines
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PlatformError::SettingsIo("DevToolsActivePort missing path line".into()))?;
    validate_ws_path(ws_path)?;
    Ok((port, ws_path.to_owned()))
}

fn validate_ws_path(ws_path: &str) -> Result<(), PlatformError> {
    if !ws_path.starts_with("/devtools/") {
        return Err(PlatformError::SettingsIo(format!(
            "unexpected CDP path `{ws_path}`"
        )));
    }
    if ws_path.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(PlatformError::SettingsIo(
            "CDP path contains forbidden whitespace or control characters".into(),
        ));
    }
    Ok(())
}

/// Loopback-only JSON-RPC client speaking RFC 6455 WebSocket frames to a Chromium CDP endpoint.
pub struct CdpClient {
    reader: BufReader<TcpStream>,
    next_id: u64,
    mask_state: u32,
}

impl CdpClient {
    /// Connects to `ws://127.0.0.1:{port}{ws_path}` and completes the WebSocket upgrade.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] on invalid path, connect failure, or bad handshake.
    pub fn connect_loopback(
        port: u16,
        ws_path: &str,
        timeout: Duration,
    ) -> Result<Self, PlatformError> {
        validate_ws_path(ws_path)?;
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(|err| {
            PlatformError::SettingsIo(format!("CDP connect 127.0.0.1:{port}: {err}"))
        })?;
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));

        let req = format!(
            "GET {ws_path} HTTP/1.1\r\n\
Host: 127.0.0.1:{port}\r\n\
Upgrade: websocket\r\n\
Connection: Upgrade\r\n\
Sec-WebSocket-Key: {FIXED_WS_KEY}\r\n\
Sec-WebSocket-Version: 13\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|err| PlatformError::SettingsIo(format!("CDP handshake write: {err}")))?;
        stream
            .flush()
            .map_err(|err| PlatformError::SettingsIo(format!("CDP handshake flush: {err}")))?;

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        let mut total_bytes = 0usize;
        let n = reader
            .read_line(&mut status_line)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP handshake read: {err}")))?;
        total_bytes += n;
        if !status_line.contains(" 101") {
            return Err(PlatformError::SettingsIo(format!(
                "CDP upgrade rejected: {}",
                status_line.trim()
            )));
        }

        loop {
            let mut header = String::new();
            let read = reader
                .read_line(&mut header)
                .map_err(|err| PlatformError::SettingsIo(format!("CDP header read: {err}")))?;
            if read == 0 {
                return Err(PlatformError::SettingsIo(
                    "CDP handshake closed unexpectedly".into(),
                ));
            }
            total_bytes += read;
            if total_bytes > MAX_HTTP_HEADER_BYTES {
                return Err(PlatformError::SettingsIo(
                    "CDP handshake headers exceeded limit".into(),
                ));
            }
            if header == "\r\n" || header == "\n" {
                break;
            }
        }

        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0xA5A5_5A5A, |d| d.subsec_nanos());

        Ok(Self {
            reader,
            next_id: 1,
            mask_state: seed ^ 0x9E37_79B9,
        })
    }

    /// Sends a CDP command and waits for the matching `id` response JSON object.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] on transport errors, close frames, or CDP errors.
    pub fn call(&mut self, method: &str, params: &Value) -> Result<Value, PlatformError> {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let payload = serde_json::to_vec(&json!({
            "id": id,
            "method": method,
            "params": params,
        }))
        .map_err(|err| PlatformError::SettingsIo(format!("CDP encode: {err}")))?;

        self.write_masked_frame(0x1, &payload)?;

        for _ in 0..MAX_SKIPPED_EVENTS {
            let (opcode, data) = self.read_frame()?;
            match opcode {
                0x9 => {
                    // Ping -> Pong
                    self.write_masked_frame(0xA, &data)?;
                }
                0x8 => {
                    return Err(PlatformError::SettingsIo(
                        "CDP WebSocket closed by browser".into(),
                    ));
                }
                0x1 => {
                    let msg: Value = serde_json::from_slice(&data).map_err(|err| {
                        PlatformError::SettingsIo(format!("CDP invalid JSON: {err}"))
                    })?;
                    if msg.get("id").and_then(Value::as_u64) == Some(id) {
                        if let Some(err_obj) = msg.get("error") {
                            let detail = err_obj
                                .get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown CDP error");
                            return Err(PlatformError::SettingsIo(format!(
                                "CDP {method} failed: {detail}"
                            )));
                        }
                        return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
                    }
                }
                _ => {}
            }
        }

        Err(PlatformError::SettingsIo(format!(
            "CDP {method} timed out waiting for response id {id}"
        )))
    }

    fn next_mask(&mut self) -> [u8; 4] {
        // Simple xorshift32 per RFC 6455 client masking.
        let mut x = self.mask_state;
        if x == 0 {
            x = 0x6D2B_79F5;
        }
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.mask_state = x;
        x.to_le_bytes()
    }

    fn write_masked_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), PlatformError> {
        let len = payload.len();
        if len > MAX_FRAME_BYTES {
            return Err(PlatformError::SettingsIo(
                "CDP outgoing frame exceeded size cap".into(),
            ));
        }

        let mut header = Vec::with_capacity(14);
        header.push(0x80 | (opcode & 0x0F));
        if len <= 125 {
            #[allow(clippy::cast_possible_truncation, reason = "len <= 125 checked above")]
            header.push(0x80 | (len as u8));
        } else if len <= 65_535 {
            header.push(0x80 | 0x7E);
            #[allow(
                clippy::cast_possible_truncation,
                reason = "len <= 65_535 checked above"
            )]
            header.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            header.push(0x80 | 0x7F);
            header.extend_from_slice(&(len as u64).to_be_bytes());
        }

        let mask = self.next_mask();
        header.extend_from_slice(&mask);

        let mut masked = Vec::with_capacity(len);
        for (idx, &byte) in payload.iter().enumerate() {
            masked.push(byte ^ mask[idx & 3]);
        }

        let stream = self.reader.get_mut();
        stream
            .write_all(&header)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP frame header write: {err}")))?;
        stream
            .write_all(&masked)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP frame body write: {err}")))?;
        stream
            .flush()
            .map_err(|err| PlatformError::SettingsIo(format!("CDP frame flush: {err}")))?;
        Ok(())
    }

    fn read_frame(&mut self) -> Result<(u8, Vec<u8>), PlatformError> {
        let mut head = [0u8; 2];
        self.reader
            .read_exact(&mut head)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP frame read: {err}")))?;

        let fin = (head[0] & 0x80) != 0;
        let opcode = head[0] & 0x0F;
        let masked = (head[1] & 0x80) != 0;
        let len_code = head[1] & 0x7F;

        let payload_len: usize = match len_code {
            0..=125 => usize::from(len_code),
            126 => {
                let mut ext = [0u8; 2];
                self.reader
                    .read_exact(&mut ext)
                    .map_err(|err| PlatformError::SettingsIo(format!("CDP len16 read: {err}")))?;
                usize::from(u16::from_be_bytes(ext))
            }
            _ => {
                let mut ext = [0u8; 8];
                self.reader
                    .read_exact(&mut ext)
                    .map_err(|err| PlatformError::SettingsIo(format!("CDP len64 read: {err}")))?;
                let raw = u64::from_be_bytes(ext);
                usize::try_from(raw)
                    .map_err(|_| PlatformError::SettingsIo("CDP frame length overflow".into()))?
            }
        };

        if payload_len > MAX_FRAME_BYTES {
            return Err(PlatformError::SettingsIo(format!(
                "CDP frame length {payload_len} exceeded {MAX_FRAME_BYTES} byte cap"
            )));
        }

        let mask_key = if masked {
            let mut key = [0u8; 4];
            self.reader
                .read_exact(&mut key)
                .map_err(|err| PlatformError::SettingsIo(format!("CDP mask read: {err}")))?;
            Some(key)
        } else {
            None
        };

        let mut payload = vec![0u8; payload_len];
        self.reader
            .read_exact(&mut payload)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP payload read: {err}")))?;
        if let Some(key) = mask_key {
            for (idx, byte) in payload.iter_mut().enumerate() {
                *byte ^= key[idx & 3];
            }
        }

        if !fin && opcode == 0x1 {
            // Reassemble simple fragmented text frames within MAX_FRAME_BYTES.
            loop {
                let (next_op, chunk, is_fin) = self.read_raw_continuation()?;
                if next_op != 0x0 {
                    continue;
                }
                if payload.len().saturating_add(chunk.len()) > MAX_FRAME_BYTES {
                    return Err(PlatformError::SettingsIo(
                        "CDP fragmented message exceeded size cap".into(),
                    ));
                }
                payload.extend_from_slice(&chunk);
                if is_fin {
                    break;
                }
            }
        }

        Ok((opcode, payload))
    }

    fn read_raw_continuation(&mut self) -> Result<(u8, Vec<u8>, bool), PlatformError> {
        let mut head = [0u8; 2];
        self.reader
            .read_exact(&mut head)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP cont head read: {err}")))?;
        let is_fin = (head[0] & 0x80) != 0;
        let opcode = head[0] & 0x0F;
        let len_code = head[1] & 0x7F;
        let len = match len_code {
            0..=125 => usize::from(len_code),
            126 => {
                let mut ext = [0u8; 2];
                self.reader
                    .read_exact(&mut ext)
                    .map_err(|err| PlatformError::SettingsIo(format!("CDP cont len16: {err}")))?;
                usize::from(u16::from_be_bytes(ext))
            }
            _ => {
                let mut ext = [0u8; 8];
                self.reader
                    .read_exact(&mut ext)
                    .map_err(|err| PlatformError::SettingsIo(format!("CDP cont len64: {err}")))?;
                usize::try_from(u64::from_be_bytes(ext))
                    .map_err(|_| PlatformError::SettingsIo("CDP cont len overflow".into()))?
            }
        };
        if len > MAX_FRAME_BYTES {
            return Err(PlatformError::SettingsIo(
                "CDP continuation frame exceeded size cap".into(),
            ));
        }
        let mut data = vec![0u8; len];
        self.reader
            .read_exact(&mut data)
            .map_err(|err| PlatformError::SettingsIo(format!("CDP cont payload: {err}")))?;
        Ok((opcode, data, is_fin))
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    #[test]
    fn parses_devtools_active_port_strictly() {
        let (port, path) =
            parse_devtools_active_port("41234\n/devtools/browser/abc-def\n").unwrap();
        assert_eq!(port, 41234);
        assert_eq!(path, "/devtools/browser/abc-def");

        assert!(parse_devtools_active_port("0\n/devtools/browser/abc\n").is_err());
        assert!(parse_devtools_active_port("41234\n/not-devtools\n").is_err());
        assert!(parse_devtools_active_port("41234\n/devtools/bad path\n").is_err());
        assert!(parse_devtools_active_port("notanumber\n/devtools/browser/a\n").is_err());
    }

    #[test]
    fn performs_loopback_handshake_skips_events_and_returns_result() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n",
                )
                .unwrap();

            // Read client masked text frame.
            let mut head = [0u8; 2];
            stream.read_exact(&mut head).unwrap();
            assert_eq!(head[0], 0x81);
            assert_ne!(head[1] & 0x80, 0);
            let len = usize::from(head[1] & 0x7F);
            let mut mask = [0u8; 4];
            stream.read_exact(&mut mask).unwrap();
            let mut payload = vec![0u8; len];
            stream.read_exact(&mut payload).unwrap();
            for (i, b) in payload.iter_mut().enumerate() {
                *b ^= mask[i & 3];
            }
            let req: Value = serde_json::from_slice(&payload).unwrap();
            assert_eq!(req["method"], "Browser.getVersion");

            // Send an unrelated event first, then the matching response.
            let event = br#"{"method":"Target.targetCreated","params":{}}"#;
            stream
                .write_all(&[0x81, u8::try_from(event.len()).unwrap()])
                .unwrap();
            stream.write_all(event).unwrap();

            let resp = br#"{"id":1,"result":{"userAgent":"MockChrome/159"}}"#;
            stream
                .write_all(&[0x81, u8::try_from(resp.len()).unwrap()])
                .unwrap();
            stream.write_all(resp).unwrap();
        });

        let mut client =
            CdpClient::connect_loopback(port, "/devtools/browser/test", Duration::from_secs(2))
                .unwrap();
        let res = client.call("Browser.getVersion", &json!({})).unwrap();
        server.join().unwrap();
        assert_eq!(res["userAgent"], "MockChrome/159");
    }

    #[test]
    fn rejects_oversized_frame_length() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = stream.read(&mut req_buf).unwrap();
            stream
                .write_all(
                    b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n",
                )
                .unwrap();

            // Drain request frame.
            let mut head = [0u8; 2];
            let _ = stream.read_exact(&mut head);
            let len = usize::from(head[1] & 0x7F);
            let mut rest = vec![0u8; 4 + len];
            let _ = stream.read_exact(&mut rest);

            // Advertise 4 MiB payload (over 2 MiB limit).
            let mut frame = vec![0x81, 127];
            frame.extend_from_slice(&(4u64 * 1024 * 1024).to_be_bytes());
            let _ = stream.write_all(&frame);
        });

        let mut client =
            CdpClient::connect_loopback(port, "/devtools/browser/test", Duration::from_secs(2))
                .unwrap();
        let err = client.call("Storage.getCookies", &json!({})).unwrap_err();
        server.join().unwrap();
        assert!(err.to_string().contains("exceeded"));
    }
}
