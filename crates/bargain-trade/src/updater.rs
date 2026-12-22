//! Self-contained GitHub release checker, pure-Rust SHA-256 verifier, and atomic `AppImage` swapper.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use reqwest::{Client, Url, redirect};
use serde::Deserialize;

use crate::client::validate_url;
use crate::error::TradeError;

pub const GITHUB_REPO: &str = "luxus/bargain_poe2";
pub const RELEASES_URL: &str = "https://github.com/luxus/bargain_poe2/releases";
pub const GITHUB_API_LATEST_URL: &str =
    "https://api.github.com/repos/luxus/bargain_poe2/releases/latest";
pub const MAX_UPDATE_ASSET_BYTES: usize = 128 * 1024 * 1024;
const MAX_METADATA_BYTES: usize = 512 * 1024;
const MAX_CHECKSUM_BYTES: usize = 4 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

pub const ALLOWED_UPDATE_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Package manager channel that owns updates instead of in-place replacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManagedChannel {
    Nix,
    Flatpak,
    Distro,
}

impl ManagedChannel {
    /// Human-readable short channel label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Nix => "Nix",
            Self::Flatpak => "Flatpak",
            Self::Distro => "Package Manager",
        }
    }

    /// Short user hint explaining how to update on this channel.
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Nix => "Managed by Nix — update your flake or NixOS config.",
            Self::Flatpak => "Managed by Flatpak — run `flatpak update`.",
            Self::Distro => "Managed externally — download from GitHub Releases.",
        }
    }
}

/// Detected runtime packaging target controlling whether self-update swaps files in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateTarget {
    Swap(PathBuf),
    Managed(ManagedChannel),
    Dev,
}

/// Downloadable Linux `AppImage` release asset paired with its SHA-256 sidecar URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseAssetInfo {
    pub name: String,
    pub download_url: String,
    pub sha256_url: String,
}

/// Parsed metadata for a newer GitHub release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag: String,
    pub notes_url: String,
    pub appimage_asset: Option<ReleaseAssetInfo>,
}

/// Detects the current installation channel from process executable and environment.
#[must_use]
pub fn detect_update_target() -> UpdateTarget {
    let exe = std::env::current_exe().unwrap_or_default();
    let appimage_env = std::env::var("APPIMAGE").ok();
    let flatpak_env = std::env::var_os("FLATPAK_ID").is_some();
    detect_update_target_from(&exe, appimage_env.as_deref(), flatpak_env)
}

/// Pure target classifier testable without mutating process environment variables.
#[must_use]
pub fn detect_update_target_from(
    exe: &Path,
    appimage_env: Option<&str>,
    flatpak_env: bool,
) -> UpdateTarget {
    if let Some(raw) = appimage_env.map(str::trim).filter(|s| !s.is_empty()) {
        return UpdateTarget::Swap(PathBuf::from(raw));
    }
    let path_str = exe.to_string_lossy();
    if path_str.contains("/nix/store/") {
        return UpdateTarget::Managed(ManagedChannel::Nix);
    }
    if flatpak_env {
        return UpdateTarget::Managed(ManagedChannel::Flatpak);
    }
    if path_str.starts_with("/usr/") {
        return UpdateTarget::Managed(ManagedChannel::Distro);
    }
    if path_str.contains("/target/debug/")
        || path_str.contains("/target/release/")
        || path_str.contains("\\target\\debug\\")
        || path_str.contains("\\target\\release\\")
    {
        return UpdateTarget::Dev;
    }
    if path_str.ends_with(".AppImage") || path_str.to_ascii_lowercase().ends_with(".exe") {
        return UpdateTarget::Swap(exe.to_path_buf());
    }
    UpdateTarget::Managed(ManagedChannel::Distro)
}

/// Returns `true` when `latest` represents a strictly newer `major.minor.patch` version than `current`.
#[must_use]
pub fn tag_is_newer(current: &str, latest: &str) -> bool {
    match (parse_semver_triplet(current), parse_semver_triplet(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

fn parse_semver_triplet(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = stripped.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Builds the GitHub release notes URL for a given release tag.
#[must_use]
pub fn release_notes_url(tag: &str) -> String {
    let trimmed = tag.trim();
    if trimmed.is_empty() {
        return RELEASES_URL.to_owned();
    }
    format!("{RELEASES_URL}/tag/{trimmed}")
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// Computes lowercase hex SHA-256 digest per FIPS 180-4 with zero external dependencies.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(bytes.len() + 72);
    padded.extend_from_slice(bytes);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        compress_sha256_block(&mut state, chunk);
    }

    let mut hex = String::with_capacity(64);
    for word in state {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}

#[allow(
    clippy::many_single_char_names,
    reason = "FIPS 180-4 SHA-256 standard working variables a..h"
)]
fn compress_sha256_block(state: &mut [u32; 8], chunk: &[u8; 64]) {
    let mut schedule = [0u32; 64];
    for (idx, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
        schedule[idx] = u32::from_be_bytes(*word);
    }
    for idx in 16..64 {
        let s0 = schedule[idx - 15].rotate_right(7)
            ^ schedule[idx - 15].rotate_right(18)
            ^ (schedule[idx - 15] >> 3);
        let s1 = schedule[idx - 2].rotate_right(17)
            ^ schedule[idx - 2].rotate_right(19)
            ^ (schedule[idx - 2] >> 10);
        schedule[idx] = schedule[idx - 16]
            .wrapping_add(s0)
            .wrapping_add(schedule[idx - 7])
            .wrapping_add(s1);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (idx, &word) in schedule.iter().enumerate() {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let ch = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(ch)
            .wrapping_add(SHA256_K[idx])
            .wrapping_add(word);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let maj = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(maj);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// Extracts a 64-character hex SHA-256 digest from standard `sha256sum` output.
#[must_use]
pub fn parse_sha256_file(contents: &str) -> Option<String> {
    let token = contents.split_whitespace().next()?;
    if token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

/// Returns `true` when `bytes` matches `expected_hex` (case-insensitive SHA-256).
#[must_use]
pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let expected = expected_hex.trim().to_ascii_lowercase();
    expected.len() == 64 && sha256_hex(bytes) == expected
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

fn build_update_client(user_agent: &str) -> Result<Client, TradeError> {
    let policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many redirects");
        }
        let host = attempt.url().host_str().unwrap_or_default();
        if attempt.url().scheme() == "https" && ALLOWED_UPDATE_HOSTS.contains(&host) {
            attempt.follow()
        } else {
            attempt.error("redirect to disallowed host")
        }
    });
    Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .redirect(policy)
        .user_agent(user_agent)
        .build()
        .map_err(|err| TradeError::Network(format!("updater HTTP client init: {err}")))
}

async fn fetch_bytes_checked(
    client: &Client,
    raw_url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, TradeError> {
    let url = validate_url(raw_url, ALLOWED_UPDATE_HOSTS, false)?;
    let mut resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|err| TradeError::Network(format!("updater GET {raw_url}: {err}")))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(TradeError::ApiError {
            status: status.as_u16(),
            code: None,
            message: format!("update request failed for {raw_url}"),
        });
    }
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|err| TradeError::Network(format!("updater stream read: {err}")))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(TradeError::ResponseTooLarge { max_bytes });
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

/// Checks GitHub's latest stable release and returns `Ok(Some(ReleaseInfo))` when newer.
///
/// # Errors
/// Returns [`TradeError`] on invalid URLs, network failures, or malformed GitHub JSON.
pub async fn fetch_latest_release(
    current_version: &str,
) -> Result<Option<ReleaseInfo>, TradeError> {
    let ua = format!("bargain_poe2/{current_version}");
    let client = build_update_client(&ua)?;
    let body = fetch_bytes_checked(&client, GITHUB_API_LATEST_URL, MAX_METADATA_BYTES).await?;
    let release: GitHubRelease = serde_json::from_slice(&body)
        .map_err(|err| TradeError::Network(format!("invalid GitHub release JSON: {err}")))?;
    if release.draft || release.prerelease || !tag_is_newer(current_version, &release.tag_name) {
        return Ok(None);
    }
    let notes_url = release
        .html_url
        .filter(|u| {
            Url::parse(u).is_ok_and(|p| p.scheme() == "https" && p.host_str() == Some("github.com"))
        })
        .unwrap_or_else(|| release_notes_url(&release.tag_name));

    let asset_suffix = if cfg!(windows) {
        "-windows-x86_64.exe"
    } else {
        "-x86_64.AppImage"
    };
    let appimage_asset = release
        .assets
        .iter()
        .find(|a| a.name.ends_with(asset_suffix))
        .and_then(|asset| {
            let sidecar_name = format!("{}.sha256", asset.name);
            let sidecar = release.assets.iter().find(|a| a.name == sidecar_name)?;
            Some(ReleaseAssetInfo {
                name: asset.name.clone(),
                download_url: asset.browser_download_url.clone(),
                sha256_url: sidecar.browser_download_url.clone(),
            })
        });

    Ok(Some(ReleaseInfo {
        tag: release.tag_name,
        notes_url,
        appimage_asset,
    }))
}

/// Downloads a release `AppImage` and its `.sha256` sidecar, verifying digest and host allowlist.
///
/// # Errors
/// Returns [`TradeError`] on disallowed hosts, oversized payloads, network errors, or SHA-256 mismatch.
pub async fn download_and_verify_asset(
    asset_url: &str,
    sha256_url: &str,
) -> Result<Vec<u8>, TradeError> {
    let client = build_update_client("bargain_poe2/updater")?;
    let checksum_bytes = fetch_bytes_checked(&client, sha256_url, MAX_CHECKSUM_BYTES).await?;
    let checksum_text = String::from_utf8(checksum_bytes)
        .map_err(|_| TradeError::Network("checksum file is not valid UTF-8".into()))?;
    let expected = parse_sha256_file(&checksum_text)
        .ok_or_else(|| TradeError::Network("invalid SHA-256 sidecar format".into()))?;
    let asset_bytes = fetch_bytes_checked(&client, asset_url, MAX_UPDATE_ASSET_BYTES).await?;
    if !verify_sha256(&asset_bytes, &expected) {
        return Err(TradeError::Network(
            "downloaded update failed SHA-256 verification".into(),
        ));
    }
    Ok(asset_bytes)
}

fn artifact_paths(target: &Path) -> (PathBuf, PathBuf) {
    let file_name = target.file_name().map_or_else(
        || "bargain_poe2".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    (
        parent.join(format!("{file_name}.new")),
        parent.join(format!("{file_name}.old")),
    )
}

/// Atomically replaces `target` via `.new` (`0o755`) and `.old` backup with rollback on rename error.
///
/// # Errors
/// Returns [`TradeError::CacheIo`] on filesystem write, chmod, or rename failure.
pub fn swap_binary(target: &Path, bytes: &[u8]) -> Result<(), TradeError> {
    let (new_path, old_path) = artifact_paths(target);
    let mut file = fs::File::create(&new_path)
        .map_err(|err| TradeError::CacheIo(format!("create {}: {err}", new_path.display())))?;
    let write_res = (|| -> Result<(), TradeError> {
        file.write_all(bytes)
            .map_err(|err| TradeError::CacheIo(format!("write update: {err}")))?;
        file.sync_all()
            .map_err(|err| TradeError::CacheIo(format!("sync update: {err}")))?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&new_path, fs::Permissions::from_mode(0o755))
                .map_err(|err| TradeError::CacheIo(format!("chmod update: {err}")))?;
        }
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&new_path);
        return Err(err);
    }

    let _ = fs::remove_file(&old_path);
    if target.exists() {
        fs::rename(target, &old_path).map_err(|err| {
            let _ = fs::remove_file(&new_path);
            TradeError::CacheIo(format!("backup {}: {err}", target.display()))
        })?;
    }
    if let Err(err) = fs::rename(&new_path, target) {
        if old_path.exists() {
            let _ = fs::rename(&old_path, target);
        }
        let _ = fs::remove_file(&new_path);
        return Err(TradeError::CacheIo(format!(
            "replace {}: {err}",
            target.display()
        )));
    }
    Ok(())
}

/// Removes stale `.new` and `.old` sidecar artifacts left by prior updates (best-effort).
pub fn sweep_stale_update_artifacts(target: &Path) {
    let (new_path, old_path) = artifact_paths(target);
    let _ = fs::remove_file(new_path);
    let _ = fs::remove_file(old_path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert!(verify_sha256(
            b"abc",
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        ));
        assert!(!verify_sha256(
            b"abcd",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ));
    }

    #[test]
    fn semver_comparison_and_sha256_parsing_work() {
        assert!(tag_is_newer("0.1.1", "v0.1.2"));
        assert!(tag_is_newer("0.1.1", "v0.2.0"));
        assert!(tag_is_newer("v0.1.1", "1.0.0"));
        assert!(!tag_is_newer("0.1.1", "v0.1.1"));
        assert!(!tag_is_newer("0.2.0", "v0.1.9"));
        assert!(!tag_is_newer("0.1.1", "nightly"));

        let sample = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  bargain_poe2-0.2.0-x86_64.AppImage\n";
        assert_eq!(
            parse_sha256_file(sample).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(parse_sha256_file("not-a-hash file.bin"), None);
    }

    #[test]
    fn detects_update_targets_and_rejects_disallowed_hosts() {
        assert_eq!(
            detect_update_target_from(Path::new("/usr/bin/app"), Some("/tmp/x.AppImage"), false),
            UpdateTarget::Swap(PathBuf::from("/tmp/x.AppImage"))
        );
        assert_eq!(
            detect_update_target_from(
                Path::new("/nix/store/abc-bargain/bin/bargain_poe2"),
                None,
                false
            ),
            UpdateTarget::Managed(ManagedChannel::Nix)
        );
        assert_eq!(
            detect_update_target_from(Path::new("/app/bin/bargain_poe2"), None, true),
            UpdateTarget::Managed(ManagedChannel::Flatpak)
        );
        assert_eq!(
            detect_update_target_from(Path::new("/usr/bin/bargain_poe2"), None, false),
            UpdateTarget::Managed(ManagedChannel::Distro)
        );
        assert_eq!(
            detect_update_target_from(Path::new("/repo/target/debug/bargain_poe2"), None, false),
            UpdateTarget::Dev
        );
        assert_eq!(
            detect_update_target_from(
                Path::new(r"C:\repo\target\release\bargain_poe2.exe"),
                None,
                false
            ),
            UpdateTarget::Dev
        );
        assert_eq!(
            detect_update_target_from(
                Path::new(r"C:\Apps\bargain_poe2\bargain_poe2.exe"),
                None,
                false
            ),
            UpdateTarget::Swap(PathBuf::from(r"C:\Apps\bargain_poe2\bargain_poe2.exe"))
        );

        assert!(validate_url(GITHUB_API_LATEST_URL, ALLOWED_UPDATE_HOSTS, false).is_ok());
        assert!(
            validate_url(
                "https://evil.example/app.AppImage",
                ALLOWED_UPDATE_HOSTS,
                false
            )
            .is_err()
        );
        assert!(
            validate_url(
                "http://github.com/luxus/bargain_poe2",
                ALLOWED_UPDATE_HOSTS,
                false
            )
            .is_err()
        );
    }
}
