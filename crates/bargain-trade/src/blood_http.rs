//! Safe Rust FFI wrapper around Blood `bargain_core` HTTP/1.1 + TLS 1.3 client and URL validator.

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::TradeError;

unsafe extern "C" {
    fn blood_thread_enter() -> i32;
    fn blood_thread_leave();
    fn bargain_blood_validate_url(
        raw_ptr: *const u8,
        raw_len: usize,
        allowed_hosts_ptr: *const u8,
        allowed_hosts_len: usize,
        allow_loopback_http: i32,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_http_send(req_json_ptr: *const u8, req_json_len: usize) -> u64;
    fn bargain_blood_http_read_meta(
        handle: u64,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_http_read_body(
        handle: u64,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_http_close(handle: u64) -> i32;
}

struct ThreadGuard;

impl ThreadGuard {
    fn enter() -> Self {
        // SAFETY: `blood_thread_enter` registers the calling OS thread with the Blood runtime
        // once per thread; the matching `blood_thread_leave` runs when the TLS guard drops.
        unsafe {
            let _ = blood_thread_enter();
        }
        Self
    }
}

impl Drop for ThreadGuard {
    fn drop(&mut self) {
        // SAFETY: Matches the prior `blood_thread_enter` call on this thread before thread exit.
        unsafe {
            blood_thread_leave();
        }
    }
}

fn ensure_blood_thread() {
    thread_local! {
        static GUARD: ThreadGuard = ThreadGuard::enter();
    }
    GUARD.with(|_| ());
}

/// Returns `(null, 0)` for empty slices so Blood's pairwise pointer-overlap check never
/// observes `NonNull::dangling()`.
fn slice_ptr_len(bytes: &[u8]) -> (*const u8, usize) {
    if bytes.is_empty() {
        (std::ptr::null(), 0)
    } else {
        (bytes.as_ptr(), bytes.len())
    }
}

fn mut_slice_ptr_len(bytes: &mut [u8]) -> (*mut u8, usize) {
    if bytes.is_empty() {
        (std::ptr::null_mut(), 0)
    } else {
        (bytes.as_mut_ptr(), bytes.len())
    }
}

struct ReplyHandle(u64);

impl Drop for ReplyHandle {
    fn drop(&mut self) {
        if self.0 != 0 {
            ensure_blood_thread();
            // SAFETY: `self.0` was returned by `bargain_blood_http_send` and is exclusively
            // owned by this wrapper, so dropping it once releases the boxed Blood reply.
            unsafe {
                let _ = bargain_blood_http_close(self.0);
            }
        }
    }
}

/// Request specification serialized across the Blood C ABI.
#[derive(Clone, Debug, Serialize)]
pub struct HttpRequestSpec<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: &'a [(String, String)],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<&'a str>,
    pub is_json_body: bool,
    pub connect_ms: u64,
    pub headers_ms: u64,
    pub total_ms: u64,
    pub idle_ms: u64,
    pub max_bytes: u64,
    pub max_redirects: u64,
    pub allowed_hosts: &'a [&'a str],
    pub allow_loopback_http: bool,
}

/// Buffered HTTP response returned by Blood `pkg/http` + `pkg/tls`.
#[derive(Clone, Debug)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub final_url: String,
}

impl HttpResponse {
    /// Returns the first header value matching `name` ASCII case-insensitively.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Decodes the response body as UTF-8 text.
    ///
    /// # Errors
    /// Returns [`TradeError::Network`] if the body is not valid UTF-8.
    pub fn text(self) -> Result<String, TradeError> {
        String::from_utf8(self.body)
            .map_err(|err| TradeError::Network(format!("non-UTF-8 body: {err}")))
    }

    /// Returns whether `status` is 2xx (`200..=299`).
    #[must_use]
    pub const fn is_success(&self) -> bool {
        self.status >= 200 && self.status < 300
    }

    /// Returns whether `status` is 3xx (`300..=399`).
    #[must_use]
    pub const fn is_redirection(&self) -> bool {
        self.status >= 300 && self.status < 400
    }
}

#[derive(Deserialize)]
struct MetaEnvelope {
    ok: bool,
    #[serde(default)]
    status: u16,
    #[serde(default)]
    headers: Vec<(String, String)>,
    #[serde(default)]
    final_url: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    message: String,
}

/// Validates scheme, absence of userinfo, and host allowlist via Blood `bargain_core`.
///
/// # Errors
/// Returns [`TradeError::InvalidUrl`] if any boundary check fails.
pub fn validate_url_blood(
    raw: &str,
    allowed_hosts: &[&str],
    allow_loopback_http: bool,
) -> Result<String, TradeError> {
    ensure_blood_thread();
    let hosts_joined = allowed_hosts.join("\n");
    let (raw_ptr, raw_len) = slice_ptr_len(raw.as_bytes());
    let (hosts_ptr, hosts_len) = slice_ptr_len(hosts_joined.as_bytes());
    let allow_flag = i32::from(allow_loopback_http);

    let mut buf = vec![0u8; 1024];
    for _ in 0..3 {
        let mut needed: u64 = 0;
        let (out_ptr, out_len) = mut_slice_ptr_len(&mut buf);
        // SAFETY: All input/output pointers remain valid and non-overlapping for the duration
        // of this synchronous C call, and empty slices pass `(null, 0)`.
        let rc = unsafe {
            bargain_blood_validate_url(
                raw_ptr,
                raw_len,
                hosts_ptr,
                hosts_len,
                allow_flag,
                out_ptr,
                out_len,
                &raw mut needed,
            )
        };
        let needed_usize = usize::try_from(needed).unwrap_or(usize::MAX);
        if rc == 2 && needed_usize <= 64 * 1024 {
            buf.resize(needed_usize, 0);
            continue;
        }
        let text = String::from_utf8_lossy(&buf[..needed_usize.min(buf.len())]).into_owned();
        return if rc == 1 {
            Ok(text)
        } else {
            Err(TradeError::InvalidUrl(text))
        };
    }

    Err(TradeError::InvalidUrl(
        "URL exceeds validation buffer".into(),
    ))
}

fn read_handle_bytes(
    handle: u64,
    is_body: bool,
    initial_cap: usize,
) -> Result<Vec<u8>, TradeError> {
    let mut buf = vec![0u8; initial_cap];
    for _ in 0..3 {
        let mut needed: u64 = 0;
        let (out_ptr, out_len) = mut_slice_ptr_len(&mut buf);
        // SAFETY: `handle` is a live reply handle owned by the caller, and `out_ptr`/`out_len`
        // describe a uniquely borrowed stack/heap buffer valid for this synchronous call.
        let rc = unsafe {
            if is_body {
                bargain_blood_http_read_body(handle, out_ptr, out_len, &raw mut needed)
            } else {
                bargain_blood_http_read_meta(handle, out_ptr, out_len, &raw mut needed)
            }
        };
        let needed_usize = usize::try_from(needed).unwrap_or(usize::MAX);
        if rc == 2 {
            buf.resize(needed_usize, 0);
            continue;
        }
        if rc != 1 {
            return Err(TradeError::Network(if is_body {
                "failed to read HTTP response body from Blood runtime".into()
            } else {
                "failed to read HTTP response metadata from Blood runtime".into()
            }));
        }
        buf.truncate(needed_usize);
        return Ok(buf);
    }
    Err(TradeError::Network(
        "HTTP response buffer resized repeatedly".into(),
    ))
}

/// Executes a synchronous HTTP/1.1 or TLS 1.3 request through Blood `pkg/http` + `pkg/tls`.
///
/// # Errors
/// Returns [`TradeError::InvalidUrl`], [`TradeError::ResponseTooLarge`], or [`TradeError::Network`].
pub fn send_http(spec: &HttpRequestSpec<'_>) -> Result<HttpResponse, TradeError> {
    ensure_blood_thread();
    let req_json = serde_json::to_vec(spec)
        .map_err(|err| TradeError::Network(format!("serialize HTTP request: {err}")))?;
    let (req_ptr, req_len) = slice_ptr_len(&req_json);

    // SAFETY: `req_ptr`/`req_len` point to an immutable buffer valid for the duration of this
    // synchronous call; the returned handle is immediately wrapped in `ReplyHandle` for RAII drop.
    let raw_handle = unsafe { bargain_blood_http_send(req_ptr, req_len) };
    if raw_handle == 0 {
        return Err(TradeError::Network(
            "Blood HTTP runtime failed to allocate reply handle".into(),
        ));
    }
    let handle = ReplyHandle(raw_handle);

    let meta_bytes = read_handle_bytes(handle.0, false, 4096)?;
    let meta: MetaEnvelope = serde_json::from_slice(&meta_bytes)
        .map_err(|err| TradeError::Network(format!("invalid Blood HTTP metadata: {err}")))?;
    if !meta.ok {
        return Err(match meta.kind.as_str() {
            "too_large" => TradeError::ResponseTooLarge {
                max_bytes: usize::try_from(spec.max_bytes).unwrap_or(usize::MAX),
            },
            "invalid_url" => TradeError::InvalidUrl(meta.message),
            _ => TradeError::Network(meta.message),
        });
    }

    let body = read_handle_bytes(handle.0, true, 0)?;
    Ok(HttpResponse {
        status: meta.status,
        headers: meta.headers,
        body,
        final_url: meta.final_url,
    })
}

/// Percent-encodes a single URL path or query component (RFC 3986 unreserved characters kept).
#[must_use]
pub fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            use std::fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Converts a `Duration` to milliseconds (clamping zero to `0` and saturating at `u64::MAX`).
#[must_use]
pub fn duration_ms(dur: Duration) -> u64 {
    u64::try_from(dur.as_millis()).unwrap_or(u64::MAX)
}

/// Helper to merge extra headers over base headers (case-insensitive replacement).
#[must_use]
pub fn merge_headers(
    base: &[(String, String)],
    extra: &[(String, String)],
) -> Vec<(String, String)> {
    if extra.is_empty() {
        return base.to_vec();
    }
    let mut out = base.to_vec();
    let mut index: HashMap<String, usize> = out
        .iter()
        .enumerate()
        .map(|(i, (k, _))| (k.to_ascii_lowercase(), i))
        .collect();
    for (k, v) in extra {
        let key = k.to_ascii_lowercase();
        if let Some(&pos) = index.get(&key) {
            out[pos] = (k.clone(), v.clone());
        } else {
            index.insert(key, out.len());
            out.push((k.clone(), v.clone()));
        }
    }
    out
}
