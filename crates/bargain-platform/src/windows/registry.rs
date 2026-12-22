//! Direct Win32 `HKCU` registry helpers for Chrome/Edge/Brave/Vivaldi Native Messaging hosts.

use std::path::{Path, PathBuf};
use std::ptr;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};

use crate::error::PlatformError;

/// Per-user Chromium browser `NativeMessagingHosts` subkeys under `HKCU`.
pub const BROWSER_NATIVE_HOST_KEYS: &[&str] = &[
    r"Software\Google\Chrome\NativeMessagingHosts",
    r"Software\Chromium\NativeMessagingHosts",
    r"Software\Microsoft\Edge\NativeMessagingHosts",
    r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
    r"Software\Vivaldi\NativeMessagingHosts",
];

fn normalize_windows_path_str(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        return rest.to_owned();
    }
    raw.to_owned()
}

/// Strips Windows verbatim prefixes (`\\?\` / `\\?\UNC\`) that Chromium rejects in host manifests.
#[must_use]
pub fn normalize_windows_path(path: &Path) -> PathBuf {
    match path.to_str() {
        Some(raw) => PathBuf::from(normalize_windows_path_str(raw)),
        None => path.to_path_buf(),
    }
}

fn is_valid_host_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn encode_utf16_nul(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Writes the default `REG_SZ` value under each browser's `HKCU\...\NativeMessagingHosts\{host_name}`.
///
/// # Errors
/// Returns [`PlatformError::WindowsApi`] if `host_name` is invalid, `manifest_path` is not UTF-8,
/// or a registry write fails.
pub fn register_native_messaging_host(
    host_name: &str,
    manifest_path: &Path,
) -> Result<Vec<String>, PlatformError> {
    if !is_valid_host_name(host_name) {
        return Err(PlatformError::WindowsApi(format!(
            "invalid native messaging host name `{host_name}`"
        )));
    }
    let normalized = normalize_windows_path(manifest_path);
    let manifest_str = normalized
        .to_str()
        .ok_or_else(|| PlatformError::WindowsApi("manifest path is not valid UTF-8".to_owned()))?;
    let value_utf16 = encode_utf16_nul(manifest_str);
    let byte_len = u32::try_from(value_utf16.len().saturating_mul(2))
        .map_err(|_| PlatformError::WindowsApi("manifest path exceeds REG_SZ length".to_owned()))?;

    let mut registered = Vec::with_capacity(BROWSER_NATIVE_HOST_KEYS.len());
    for base_key in BROWSER_NATIVE_HOST_KEYS {
        let subkey = format!(r"{base_key}\{host_name}");
        let subkey_utf16 = encode_utf16_nul(&subkey);
        let mut hkey: HKEY = ptr::null_mut();
        // SAFETY: `subkey_utf16` is NUL-terminated and `hkey` is a valid out-pointer.
        let create_status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey_utf16.as_ptr(),
                0,
                ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                ptr::null(),
                &raw mut hkey,
                ptr::null_mut(),
            )
        };
        if create_status != ERROR_SUCCESS {
            return Err(PlatformError::WindowsApi(format!(
                "RegCreateKeyExW failed for HKCU\\{subkey} (error {create_status})"
            )));
        }

        // SAFETY: `hkey` is valid from `RegCreateKeyExW`; `value_utf16` spans `byte_len` bytes.
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                ptr::null(),
                0,
                REG_SZ,
                value_utf16.as_ptr().cast::<u8>(),
                byte_len,
            )
        };
        // SAFETY: Releases the registry handle opened by `RegCreateKeyExW`.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if set_status != ERROR_SUCCESS {
            return Err(PlatformError::WindowsApi(format!(
                "RegSetValueExW failed for HKCU\\{subkey} (error {set_status})"
            )));
        }
        registered.push(format!(r"HKCU\{subkey}"));
    }

    Ok(registered)
}

/// Reads the registered Chrome `NativeMessagingHosts` manifest path for `host_name`, if present.
#[must_use]
pub fn native_messaging_host_registered_path(host_name: &str) -> Option<PathBuf> {
    if !is_valid_host_name(host_name) {
        return None;
    }
    let subkey = format!(r"{}\{host_name}", BROWSER_NATIVE_HOST_KEYS[0]);
    let subkey_utf16 = encode_utf16_nul(&subkey);
    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `subkey_utf16` is NUL-terminated and `hkey` is a valid out-pointer.
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey_utf16.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &raw mut hkey,
        )
    };
    if open_status != ERROR_SUCCESS {
        return None;
    }

    let mut value_type: u32 = 0;
    let mut buf_bytes: u32 = 0;
    // SAFETY: Queries required byte size for the default value on the opened handle.
    let size_status = unsafe {
        RegQueryValueExW(
            hkey,
            ptr::null(),
            ptr::null_mut(),
            &raw mut value_type,
            ptr::null_mut(),
            &raw mut buf_bytes,
        )
    };
    if size_status != ERROR_SUCCESS || value_type != REG_SZ || buf_bytes == 0 || buf_bytes > 8192 {
        // SAFETY: Closes the registry handle opened above.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return None;
    }

    let mut buf = vec![0u16; (buf_bytes as usize).div_ceil(2)];
    let mut actual_bytes = buf_bytes;
    // SAFETY: `buf` holds at least `actual_bytes` writable bytes.
    let read_status = unsafe {
        RegQueryValueExW(
            hkey,
            ptr::null(),
            ptr::null_mut(),
            &raw mut value_type,
            buf.as_mut_ptr().cast::<u8>(),
            &raw mut actual_bytes,
        )
    };
    // SAFETY: Closes the registry handle opened above.
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if read_status != ERROR_SUCCESS || value_type != REG_SZ {
        return None;
    }

    let units = (actual_bytes as usize / 2).min(buf.len());
    let trimmed = &buf[..units];
    let end = trimmed
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(trimmed.len());
    let decoded = String::from_utf16_lossy(&trimmed[..end]);
    if decoded.trim().is_empty() {
        None
    } else {
        Some(PathBuf::from(decoded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_verbatim_windows_prefixes() {
        assert_eq!(
            normalize_windows_path(Path::new(r"\\?\C:\Users\player\bargain_poe2.exe")),
            PathBuf::from(r"C:\Users\player\bargain_poe2.exe")
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"\\?\UNC\server\share\bargain_poe2.exe")),
            PathBuf::from(r"\\server\share\bargain_poe2.exe")
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"C:\Tools\bargain_poe2.exe")),
            PathBuf::from(r"C:\Tools\bargain_poe2.exe")
        );
    }

    #[test]
    fn rejects_invalid_native_host_names() {
        assert!(register_native_messaging_host("", Path::new(r"C:\host.json")).is_err());
        assert!(register_native_messaging_host(r"bad\name", Path::new(r"C:\host.json")).is_err());
        assert!(register_native_messaging_host("bad\0name", Path::new(r"C:\host.json")).is_err());
        assert!(native_messaging_host_registered_path(r"bad\name").is_none());
    }
}
