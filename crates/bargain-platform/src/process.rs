//! Process tree inspection for detecting nested Gamescope and its inner `DISPLAY`.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use crate::error::PlatformError;

const MAX_PROC_HOPS: usize = 32;
const MAX_STAT_BYTES: u64 = 16 * 1024;
const MAX_ENVIRON_BYTES: u64 = 512 * 1024;

/// Subset of `/proc/<pid>/stat` fields used for ancestry walking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcStat {
    pub pid: u32,
    pub comm: String,
    pub ppid: u32,
}

/// Detected nested Gamescope ancestor and optional inner XWayland `DISPLAY`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamescopeInfo {
    pub gamescope_pid: u32,
    pub inner_display: Option<String>,
    pub poe2_pid: Option<u32>,
}

/// Parses `/proc/<pid>/stat`, splitting on the final `)` so command names with
/// spaces or parentheses are handled accurately.
#[must_use]
pub fn parse_proc_stat(content: &str) -> Option<ProcStat> {
    let open = content.find('(')?;
    let close = content.rfind(')')?;
    if close <= open {
        return None;
    }
    let pid = content.get(..open)?.trim().parse::<u32>().ok()?;
    let comm = content.get(open + 1..close)?.to_owned();
    let rest = content.get(close + 1..)?;
    let mut fields = rest.split_whitespace();
    let _state = fields.next()?;
    let parent_pid = fields.next()?.parse::<u32>().ok()?;
    Some(ProcStat {
        pid,
        comm,
        ppid: parent_pid,
    })
}

/// Extracts `key`'s value from NUL-delimited `/proc/<pid>/environ` bytes.
#[must_use]
pub fn parse_proc_environ_var(bytes: &[u8], key: &str) -> Option<String> {
    let prefix = format!("{key}=");
    let prefix_bytes = prefix.as_bytes();
    for entry in bytes.split(|b| *b == 0) {
        if let Some(value) = entry.strip_prefix(prefix_bytes) {
            let text = String::from_utf8_lossy(value).into_owned();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

/// Walks `/proc` starting at `pid` to detect whether the process runs inside Gamescope.
///
/// # Errors
/// Returns [`PlatformError::GamescopeBridge`] if the initial PID cannot be validated
/// due to unexpected I/O errors other than `NotFound` or `PermissionDenied`.
pub fn detect_gamescope(pid: u32) -> Result<Option<GamescopeInfo>, PlatformError> {
    detect_gamescope_in(Path::new("/proc"), pid)
}

/// Testable variant of [`detect_gamescope`] rooted at an arbitrary `proc_root`.
///
/// # Errors
/// Returns [`PlatformError::GamescopeBridge`] on malformed or unreadable critical state.
pub fn detect_gamescope_in(
    proc_root: &Path,
    start_pid: u32,
) -> Result<Option<GamescopeInfo>, PlatformError> {
    if start_pid == 0 {
        return Ok(None);
    }

    let mut current = start_pid;
    let mut visited = HashSet::new();
    let mut gamescope_pid = None;

    for _ in 0..MAX_PROC_HOPS {
        if current == 0 || !visited.insert(current) {
            break;
        }
        let Some(stat) = read_proc_stat(proc_root, current) else {
            break;
        };
        if stat.comm == "gamescope" {
            gamescope_pid = Some(stat.pid);
            break;
        }
        if stat.ppid == current {
            break;
        }
        current = stat.ppid;
    }

    let Some(gs_pid) = gamescope_pid else {
        return Ok(None);
    };

    let (poe2_pid, inner_display) = if start_pid == gs_pid {
        find_poe2_child_display(proc_root, gs_pid)
    } else {
        (Some(start_pid), read_proc_display(proc_root, start_pid))
    };

    Ok(Some(GamescopeInfo {
        gamescope_pid: gs_pid,
        inner_display,
        poe2_pid,
    }))
}

fn find_poe2_child_display(proc_root: &Path, gamescope_pid: u32) -> (Option<u32>, Option<String>) {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return (None, None);
    };
    let mut fallback_display = None;

    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        let Some(stat) = read_proc_stat(proc_root, pid) else {
            continue;
        };
        if stat.ppid != gamescope_pid {
            continue;
        }
        let display = read_proc_display(proc_root, pid);
        if is_poe2_comm(&stat.comm) {
            return (Some(pid), display);
        }
        if fallback_display.is_none() {
            fallback_display = display;
        }
    }

    (None, fallback_display)
}

fn is_poe2_comm(comm: &str) -> bool {
    let lower = comm.to_ascii_lowercase();
    lower.contains("pathofexile")
}

fn read_proc_stat(proc_root: &Path, pid: u32) -> Option<ProcStat> {
    let path = proc_root.join(pid.to_string()).join("stat");
    let text = read_limited_utf8(&path, MAX_STAT_BYTES)?;
    parse_proc_stat(&text)
}

fn read_proc_display(proc_root: &Path, pid: u32) -> Option<String> {
    let path = proc_root.join(pid.to_string()).join("environ");
    let bytes = read_limited_bytes(&path, MAX_ENVIRON_BYTES)?;
    parse_proc_environ_var(&bytes, "DISPLAY")
}

fn read_limited_bytes(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(limit + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > limit {
        return None;
    }
    Some(buf)
}

fn read_limited_utf8(path: &Path, limit: u64) -> Option<String> {
    let bytes = read_limited_bytes(path, limit)?;
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stat_with_spaces_and_parentheses() {
        let line = "1234 (My Game (2)) S 567 1234 1234 0 -1 4194304";
        let stat = parse_proc_stat(line).unwrap();
        assert_eq!(stat.pid, 1234);
        assert_eq!(stat.comm, "My Game (2)");
        assert_eq!(stat.ppid, 567);
    }

    #[test]
    fn extracts_env_var_from_nul_delimited_bytes() {
        let env = b"WAYLAND_DISPLAY=wayland-1\0DISPLAY=:2\0HOME=/home/player\0";
        assert_eq!(
            parse_proc_environ_var(env, "DISPLAY").as_deref(),
            Some(":2")
        );
        assert_eq!(parse_proc_environ_var(env, "MISSING"), None);
    }

    #[test]
    fn detects_gamescope_ancestor_and_cycle_safely() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        for (pid, stat, env) in [
            (
                100u32,
                "100 (gamescope) S 1 1 1\n",
                b"DISPLAY=:0\0".as_slice(),
            ),
            (
                200u32,
                "200 (PathOfExile.exe) S 100 1 1\n",
                b"DISPLAY=:1\0".as_slice(),
            ),
            (300u32, "300 (loop) S 301 1 1\n", b"".as_slice()),
            (301u32, "301 (loop2) S 300 1 1\n", b"".as_slice()),
        ] {
            let dir = root.join(pid.to_string());
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("stat"), stat).unwrap();
            fs::write(dir.join("environ"), env).unwrap();
        }

        let info = detect_gamescope_in(root, 200).unwrap().unwrap();
        assert_eq!(info.gamescope_pid, 100);
        assert_eq!(info.inner_display.as_deref(), Some(":1"));
        assert_eq!(info.poe2_pid, Some(200));

        let from_gs = detect_gamescope_in(root, 100).unwrap().unwrap();
        assert_eq!(from_gs.gamescope_pid, 100);
        assert_eq!(from_gs.inner_display.as_deref(), Some(":1"));
        assert_eq!(from_gs.poe2_pid, Some(200));

        assert_eq!(detect_gamescope_in(root, 300).unwrap(), None);
    }
}
