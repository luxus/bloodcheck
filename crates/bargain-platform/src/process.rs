//! Process tree inspection for detecting nested Gamescope and its inner `DISPLAY`.

use std::collections::{HashMap, HashSet};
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

/// Detected Gamescope compositor ancestor and optional inner XWayland `DISPLAY`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamescopeInfo {
    pub gamescope_pid: u32,
    pub inner_display: Option<String>,
    pub poe2_pid: Option<u32>,
    /// True when Gamescope was launched with `--backend headless` (not nested inside Hyprland).
    pub headless: bool,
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

/// Scans `/proc` for a running PoE 2 process hosted inside any Gamescope compositor.
#[must_use]
pub fn find_running_gamescope_poe2() -> Option<GamescopeInfo> {
    find_running_gamescope_poe2_in(Path::new("/proc"))
}

/// Testable variant of [`find_running_gamescope_poe2`] rooted at `proc_root`.
#[must_use]
pub fn find_running_gamescope_poe2_in(proc_root: &Path) -> Option<GamescopeInfo> {
    let stats = read_all_proc_stats(proc_root)?;
    let mut pids: Vec<u32> = stats.keys().copied().collect();
    pids.sort_unstable();

    for pid in pids {
        let Some(stat) = stats.get(&pid) else {
            continue;
        };
        let cmdline = read_proc_cmdline(proc_root, pid);
        if !is_gamescope_process(&stat.comm, cmdline.as_deref()) {
            continue;
        }
        let (poe2_pid, inner_display) = find_poe2_descendant_display(proc_root, &stats, pid);
        if poe2_pid.is_some() {
            return Some(GamescopeInfo {
                gamescope_pid: pid,
                inner_display,
                poe2_pid,
                headless: is_headless_gamescope(cmdline.as_deref()),
            });
        }
    }
    None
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
    let mut gamescope_cmdline = None;

    for _ in 0..MAX_PROC_HOPS {
        if current == 0 || !visited.insert(current) {
            break;
        }
        let Some(stat) = read_proc_stat(proc_root, current) else {
            break;
        };
        let cmdline = read_proc_cmdline(proc_root, current);
        if is_gamescope_process(&stat.comm, cmdline.as_deref()) {
            gamescope_pid = Some(stat.pid);
            gamescope_cmdline = cmdline;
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
        let stats = read_all_proc_stats(proc_root).unwrap_or_default();
        find_poe2_descendant_display(proc_root, &stats, gs_pid)
    } else {
        (Some(start_pid), read_proc_display(proc_root, start_pid))
    };

    Ok(Some(GamescopeInfo {
        gamescope_pid: gs_pid,
        inner_display,
        poe2_pid,
        headless: is_headless_gamescope(gamescope_cmdline.as_deref()),
    }))
}

fn is_gamescope_process(comm: &str, cmdline: Option<&str>) -> bool {
    if comm == "gamescopereaper" {
        return false;
    }
    if comm == "gamescope" || comm == "gamescope-wl" {
        return true;
    }
    if let Some(cmd) = cmdline
        && let Some(first_arg) = cmd.split_whitespace().next()
    {
        let basename = Path::new(first_arg)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(first_arg);
        if basename.ends_with("gamescope") {
            return true;
        }
    }
    false
}

fn is_headless_gamescope(cmdline: Option<&str>) -> bool {
    let Some(cmd) = cmdline else {
        return false;
    };
    let mut args = cmd.split_whitespace();
    while let Some(arg) = args.next() {
        if arg == "--backend=headless" {
            return true;
        }
        if arg == "--backend" && args.next() == Some("headless") {
            return true;
        }
    }
    false
}

fn read_all_proc_stats(proc_root: &Path) -> Option<HashMap<u32, ProcStat>> {
    let entries = fs::read_dir(proc_root).ok()?;
    let mut stats: HashMap<u32, ProcStat> = HashMap::new();
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if let Some(stat) = read_proc_stat(proc_root, pid) {
            stats.insert(pid, stat);
        }
    }
    Some(stats)
}

fn find_poe2_descendant_display(
    proc_root: &Path,
    stats: &HashMap<u32, ProcStat>,
    gamescope_pid: u32,
) -> (Option<u32>, Option<String>) {
    let host_display = read_proc_display(proc_root, gamescope_pid);

    let mut poe2_same_display: Option<(u32, String)> = None;
    let mut fallback_inner: Option<String> = None;
    let mut fallback_any: Option<String> = None;

    let mut pids: Vec<u32> = stats.keys().copied().collect();
    pids.sort_unstable();

    for pid in pids {
        if pid == gamescope_pid || !is_descendant_of(stats, pid, gamescope_pid) {
            continue;
        }
        let Some(stat) = stats.get(&pid) else {
            continue;
        };
        let cmdline = read_proc_cmdline(proc_root, pid);
        let display = read_proc_display(proc_root, pid);
        let differs_from_host = display.as_deref().is_some() && display != host_display;

        if is_poe2_process(&stat.comm, cmdline.as_deref()) {
            if differs_from_host {
                return (Some(pid), display);
            }
            if let Some(disp) = display
                && poe2_same_display.is_none()
            {
                poe2_same_display = Some((pid, disp));
            }
        } else if differs_from_host && fallback_inner.is_none() {
            fallback_inner = display;
        } else if fallback_any.is_none() {
            fallback_any = display;
        }
    }

    if let Some((pid, disp)) = poe2_same_display {
        return (Some(pid), Some(disp));
    }

    (None, fallback_inner.or(fallback_any))
}

fn is_descendant_of(stats: &HashMap<u32, ProcStat>, start_pid: u32, ancestor_pid: u32) -> bool {
    let mut current = start_pid;
    let mut visited = HashSet::new();
    for _ in 0..MAX_PROC_HOPS {
        if !visited.insert(current) {
            return false;
        }
        let Some(stat) = stats.get(&current) else {
            return false;
        };
        if stat.ppid == ancestor_pid {
            return true;
        }
        if stat.ppid == 0 || stat.ppid == current {
            return false;
        }
        current = stat.ppid;
    }
    false
}

fn is_poe2_process(comm: &str, cmdline: Option<&str>) -> bool {
    let comm_lower = comm.to_ascii_lowercase();
    if comm_lower.contains("pathofexile") {
        return true;
    }
    if let Some(cmd) = cmdline {
        let cmd_lower = cmd.to_ascii_lowercase();
        return cmd_lower.contains("pathofexile") || cmd_lower.contains("2694490");
    }
    false
}

fn read_proc_stat(proc_root: &Path, pid: u32) -> Option<ProcStat> {
    let path = proc_root.join(pid.to_string()).join("stat");
    let text = read_limited_utf8(&path, MAX_STAT_BYTES)?;
    parse_proc_stat(&text)
}

fn read_proc_cmdline(proc_root: &Path, pid: u32) -> Option<String> {
    let path = proc_root.join(pid.to_string()).join("cmdline");
    let bytes = read_limited_bytes(&path, MAX_ENVIRON_BYTES)?;
    if bytes.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&bytes).replace('\0', " ");
    let trimmed = text.trim().to_owned();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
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
    fn detects_gamescope_wl_reaper_proton_chain_and_headless_flag() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        for (pid, stat, env, cmdline) in [
            (
                100u32,
                "100 (gamescope-wl) S 1 1 1\n",
                b"DISPLAY=:0\0".as_slice(),
                b"/usr/bin/punktfunk-gamescope\0--backend\0headless\0-W\x003840\0".as_slice(),
            ),
            (
                110u32,
                "110 (gamescopereaper) S 100 1 1\n",
                b"DISPLAY=:0\0".as_slice(),
                b"/usr/bin/gamescopereaper\0--\0sh\0".as_slice(),
            ),
            (
                150u32,
                "150 (pv-adverb) S 110 1 1\n",
                b"DISPLAY=:1\0".as_slice(),
                b"pv-adverb\0".as_slice(),
            ),
            (
                200u32,
                "200 (Main) S 150 1 1\n",
                b"DISPLAY=:1\0".as_slice(),
                b"S:\\steamapps\\common\\Path of Exile 2\\PathOfExileSteam.exe\0--nopatch\0"
                    .as_slice(),
            ),
            (
                300u32,
                "300 (loop) S 301 1 1\n",
                b"".as_slice(),
                b"".as_slice(),
            ),
            (
                301u32,
                "301 (loop2) S 300 1 1\n",
                b"".as_slice(),
                b"".as_slice(),
            ),
        ] {
            let dir = root.join(pid.to_string());
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("stat"), stat).unwrap();
            fs::write(dir.join("environ"), env).unwrap();
            fs::write(dir.join("cmdline"), cmdline).unwrap();
        }

        let info = detect_gamescope_in(root, 200).unwrap().unwrap();
        assert_eq!(info.gamescope_pid, 100);
        assert_eq!(info.inner_display.as_deref(), Some(":1"));
        assert_eq!(info.poe2_pid, Some(200));
        assert!(info.headless);

        let scanned = find_running_gamescope_poe2_in(root).unwrap();
        assert_eq!(scanned, info);

        assert_eq!(detect_gamescope_in(root, 300).unwrap(), None);
    }

    #[test]
    fn nested_gamescope_reports_headless_false() {
        assert!(!is_headless_gamescope(Some("gamescope -W 1920 -H 1080 --")));
        assert!(is_headless_gamescope(Some(
            "gamescope --backend headless -W 3840"
        )));
        assert!(is_headless_gamescope(Some(
            "gamescope --backend=headless -W 3840"
        )));
    }
}
