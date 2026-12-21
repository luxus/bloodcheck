//! Cross-platform filesystem helpers (config directories, symlink-safe reads, private permissions).

use std::env;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::error::PlatformError;

#[cfg(unix)]
const O_NOFOLLOW_FLAG: i32 = 0o400_000;
#[cfg(unix)]
const O_NONBLOCK_FLAG: i32 = 0o4_000;

/// Resolves the platform configuration directory for `bargain_poe2`.
///
/// - Linux/Unix: `$XDG_CONFIG_HOME/bargain_poe2` (fallback `~/.config/bargain_poe2`)
/// - Windows: `%APPDATA%\bargain_poe2`
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if no suitable environment variable is set.
pub fn default_config_dir() -> Result<PathBuf, PlatformError> {
    #[cfg(windows)]
    {
        if let Some(appdata) = env::var_os("APPDATA") {
            return Ok(PathBuf::from(appdata).join("bargain_poe2"));
        }
        Err(PlatformError::SettingsIo("APPDATA is unset".into()))
    }
    #[cfg(not(windows))]
    {
        if let Some(cfg) = env::var_os("XDG_CONFIG_HOME") {
            return Ok(PathBuf::from(cfg).join("bargain_poe2"));
        }
        if let Some(home) = env::var_os("HOME") {
            return Ok(PathBuf::from(home).join(".config").join("bargain_poe2"));
        }
        Err(PlatformError::SettingsIo(
            "neither XDG_CONFIG_HOME nor HOME is set".into(),
        ))
    }
}

/// Opens a regular file for reading, adding `O_NOFOLLOW | O_NONBLOCK` on Unix.
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if opening fails.
pub fn open_read_nofollow(path: &Path) -> Result<File, PlatformError> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(O_NOFOLLOW_FLAG | O_NONBLOCK_FLAG);
    }
    opts.open(path)
        .map_err(|err| PlatformError::SettingsIo(format!("open {}: {err}", path.display())))
}

/// Creates/truncates a temporary file for atomic writes with private mode `0600` on Unix.
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if creating the file fails.
pub fn create_private_temp(path: &Path) -> Result<File, PlatformError> {
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(O_NOFOLLOW_FLAG);
    }
    opts.open(path)
        .map_err(|err| PlatformError::SettingsIo(format!("create temp {}: {err}", path.display())))
}

/// Restricts a directory to `0700` on Unix (no-op on platforms without POSIX modes).
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if changing permissions fails on Unix.
pub fn set_private_dir_mode(path: &Path) -> Result<(), PlatformError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))
            .map_err(|err| PlatformError::SettingsIo(format!("chmod {}: {err}", path.display())))?;
    }
    let _ = path;
    Ok(())
}

/// Restricts a file to `0600` on Unix (no-op on platforms without POSIX modes).
///
/// # Errors
/// Returns [`PlatformError::SettingsIo`] if changing permissions fails on Unix.
pub fn set_private_file_mode(path: &Path) -> Result<(), PlatformError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|err| {
            PlatformError::SettingsIo(format!("chmod temp {}: {err}", path.display()))
        })?;
    }
    let _ = path;
    Ok(())
}

/// Returns a stable `(device, inode)` identity for log rotation detection on Unix.
#[must_use]
pub fn file_identity(meta: &fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}
