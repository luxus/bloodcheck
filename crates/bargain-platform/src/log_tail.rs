//! Incremental `Client.txt` tailer with EOF-start, rotation detection, and symlink refusal.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::error::PlatformError;

const MAX_POLL_BYTES: u64 = 64 * 1024;
const MAX_PARTIAL_BYTES: usize = 8 * 1024;
const O_NOFOLLOW_FLAG: i32 = 0o400_000;
const O_NONBLOCK_FLAG: i32 = 0o4_000;

/// Incremental reader for Path of Exile 2's append-only `Client.txt` log file.
#[derive(Debug)]
pub struct ClientLogTailer {
    path: PathBuf,
    offset: u64,
    dev_ino: Option<(u64, u64)>,
    partial: Vec<u8>,
}

impl ClientLogTailer {
    /// Opens `path` positioned at EOF so existing log history is never replayed.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] if `path` is missing, a symlink, or not a regular file.
    pub fn open_at_end(path: impl Into<PathBuf>) -> Result<Self, PlatformError> {
        let path = path.into();
        let meta = inspect_regular_file(&path)?;
        Ok(Self {
            path,
            offset: meta.len(),
            dev_ino: Some((meta.dev(), meta.ino())),
            partial: Vec::new(),
        })
    }

    /// Returns the watched log file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads newly appended complete lines since the previous poll.
    ///
    /// Handles log truncation and rotation automatically by resetting to offset `0`.
    ///
    /// # Errors
    /// Returns [`PlatformError::SettingsIo`] if the file is replaced with a symlink, disappears,
    /// or cannot be read.
    pub fn poll_lines(&mut self) -> Result<Vec<String>, PlatformError> {
        let meta = inspect_regular_file(&self.path)?;
        let current_dev_ino = (meta.dev(), meta.ino());
        if self.dev_ino != Some(current_dev_ino) || meta.len() < self.offset {
            self.offset = 0;
            self.partial.clear();
            self.dev_ino = Some(current_dev_ino);
        }

        if meta.len() == self.offset {
            return Ok(Vec::new());
        }

        let mut file = OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW_FLAG | O_NONBLOCK_FLAG)
            .open(&self.path)
            .map_err(|err| {
                PlatformError::SettingsIo(format!("open {}: {err}", self.path.display()))
            })?;

        let open_meta = file.metadata().map_err(|err| {
            PlatformError::SettingsIo(format!("fstat {}: {err}", self.path.display()))
        })?;
        if !open_meta.is_file() {
            return Err(PlatformError::SettingsIo(format!(
                "{} is not a regular file",
                self.path.display()
            )));
        }

        file.seek(SeekFrom::Start(self.offset)).map_err(|err| {
            PlatformError::SettingsIo(format!("seek {}: {err}", self.path.display()))
        })?;

        let mut buf = Vec::new();
        file.take(MAX_POLL_BYTES)
            .read_to_end(&mut buf)
            .map_err(|err| {
                PlatformError::SettingsIo(format!("read {}: {err}", self.path.display()))
            })?;

        if buf.is_empty() {
            return Ok(Vec::new());
        }
        self.offset = self.offset.saturating_add(buf.len() as u64);

        let mut combined = std::mem::take(&mut self.partial);
        combined.extend_from_slice(&buf);

        let mut lines = Vec::new();
        let mut start = 0;
        for (idx, &byte) in combined.iter().enumerate() {
            if byte == b'\n' {
                let slice = &combined[start..idx];
                let line = String::from_utf8_lossy(slice)
                    .trim_end_matches('\r')
                    .to_owned();
                lines.push(line);
                start = idx + 1;
            }
        }

        if start < combined.len() {
            let remainder = &combined[start..];
            if remainder.len() <= MAX_PARTIAL_BYTES {
                self.partial = remainder.to_vec();
            } else {
                // Drop oversized incomplete lines to keep memory strictly bounded.
                self.partial.clear();
            }
        }

        Ok(lines)
    }
}

fn inspect_regular_file(path: &Path) -> Result<fs::Metadata, PlatformError> {
    let meta = fs::symlink_metadata(path)
        .map_err(|err| PlatformError::SettingsIo(format!("stat {}: {err}", path.display())))?;
    if meta.file_type().is_symlink() {
        return Err(PlatformError::SettingsIo(format!(
            "{} is a symlink (refusing to follow)",
            path.display()
        )));
    }
    if !meta.is_file() {
        return Err(PlatformError::SettingsIo(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    Ok(meta)
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::unix::fs::symlink;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn starts_at_eof_and_tails_complete_and_partial_lines() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("Client.txt");
        fs::write(&path, "old line 1\nold line 2\n").unwrap();

        let mut tailer = ClientLogTailer::open_at_end(&path).unwrap();
        assert_eq!(tailer.poll_lines().unwrap(), Vec::<String>::new());

        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        write!(f, "first new\r\npartial ").unwrap();
        f.flush().unwrap();

        assert_eq!(tailer.poll_lines().unwrap(), vec!["first new"]);

        writeln!(f, "line").unwrap();
        f.flush().unwrap();

        assert_eq!(tailer.poll_lines().unwrap(), vec!["partial line"]);
    }

    #[test]
    fn handles_truncation_and_rotation() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("Client.txt");
        fs::write(&path, "initial long content that exceeds next write\n").unwrap();

        let mut tailer = ClientLogTailer::open_at_end(&path).unwrap();
        fs::write(&path, "short\n").unwrap();
        assert_eq!(tailer.poll_lines().unwrap(), vec!["short"]);

        let rotated = dir.path().join("Client.new.txt");
        fs::write(&rotated, "after rename\n").unwrap();
        fs::rename(&rotated, &path).unwrap();
        assert_eq!(tailer.poll_lines().unwrap(), vec!["after rename"]);
    }

    #[test]
    fn refuses_symlinks() {
        let dir = tempdir().unwrap();
        let real = dir.path().join("real.txt");
        let link = dir.path().join("Client.txt");
        fs::write(&real, "line\n").unwrap();
        symlink(&real, &link).unwrap();

        let err = ClientLogTailer::open_at_end(&link).unwrap_err();
        assert!(err.to_string().contains("symlink"));
    }
}
