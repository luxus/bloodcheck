//! Steam library discovery for Path of Exile 2 `Client.txt`.

use std::env;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

const POE2_APP_ID: &str = "2694490";
const MAX_VDF_BYTES: u64 = 1024 * 1024;

/// Parses Steam `libraryfolders.vdf` and extracts library root paths.
#[must_use]
pub fn parse_library_folders_vdf(vdf: &str) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for line in vdf.lines() {
        let tokens: Vec<&str> = line.split('"').collect();
        if tokens.len() >= 4 && tokens[1] == "path" {
            let raw = tokens[3].replace("\\\\", "\\");
            if !raw.is_empty() {
                let candidate = PathBuf::from(raw);
                if !libraries.contains(&candidate) {
                    libraries.push(candidate);
                }
            }
        }
    }
    libraries
}

/// Derives candidate PoE 2 `Client.txt` paths for each Steam library root.
#[must_use]
pub fn poe2_client_txt_candidates(libraries: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(libraries.len() * 2);
    for lib in libraries {
        out.push(
            lib.join("steamapps")
                .join("compatdata")
                .join(POE2_APP_ID)
                .join("pfx")
                .join("drive_c")
                .join("users")
                .join("steamuser")
                .join("Documents")
                .join("My Games")
                .join("Path of Exile 2")
                .join("logs")
                .join("Client.txt"),
        );
        out.push(
            lib.join("steamapps")
                .join("common")
                .join("Path of Exile 2")
                .join("logs")
                .join("Client.txt"),
        );
    }
    out
}

/// Derives candidate Windows PoE 2 `Client.txt` paths from Steam library roots,
/// standalone Grinding Gear Games installs, and `%USERPROFILE%`.
#[must_use]
pub fn poe2_windows_client_txt_candidates(
    libraries: &[PathBuf],
    user_profile: Option<&PathBuf>,
) -> Vec<PathBuf> {
    let mut out = Vec::with_capacity(libraries.len() + 3);
    for lib in libraries {
        out.push(
            lib.join("steamapps")
                .join("common")
                .join("Path of Exile 2")
                .join("logs")
                .join("Client.txt"),
        );
    }
    for root in [
        r"C:\Program Files (x86)\Grinding Gear Games\Path of Exile 2\logs\Client.txt",
        r"C:\Program Files\Grinding Gear Games\Path of Exile 2\logs\Client.txt",
    ] {
        let candidate = PathBuf::from(root);
        if !out.contains(&candidate) {
            out.push(candidate);
        }
    }
    if let Some(profile) = user_profile {
        let docs = profile
            .join("Documents")
            .join("My Games")
            .join("Path of Exile 2")
            .join("logs")
            .join("Client.txt");
        if !out.contains(&docs) {
            out.push(docs);
        }
    }
    out
}

/// Discovers candidate PoE 2 `Client.txt` paths from standard OS Steam/standalone locations.
#[must_use]
pub fn discover_poe2_client_txt() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let vdf_paths = [
            PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\libraryfolders.vdf"),
            PathBuf::from(r"C:\Program Files\Steam\steamapps\libraryfolders.vdf"),
        ];
        let libraries = read_vdf_libraries(&vdf_paths);
        let profile = env::var_os("USERPROFILE").map(PathBuf::from);
        poe2_windows_client_txt_candidates(&libraries, profile.as_ref())
    }
    #[cfg(not(windows))]
    {
        let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
            return Vec::new();
        };
        let vdf_paths = [
            home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
            home.join(".steam/steam/steamapps/libraryfolders.vdf"),
        ];
        let libraries = read_vdf_libraries(&vdf_paths);
        poe2_client_txt_candidates(&libraries)
    }
}

fn read_vdf_libraries(vdf_paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for path in vdf_paths {
        let Ok(file) = File::open(path) else {
            continue;
        };
        let mut text = String::new();
        if file
            .take(MAX_VDF_BYTES + 1)
            .read_to_string(&mut text)
            .is_err()
        {
            continue;
        }
        if text.len() as u64 > MAX_VDF_BYTES {
            continue;
        }
        for lib in parse_library_folders_vdf(&text) {
            if !libraries.contains(&lib) {
                libraries.push(lib);
            }
        }
    }
    libraries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vdf_and_builds_poe2_candidates() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"		"/home/player/.local/share/Steam"
        "apps"
        {
            "2694490"		"100000"
        }
    }
    "1"
    {
        "path"		"/mnt/games/SteamLibrary"
    }
}
"#;
        let libs = parse_library_folders_vdf(sample);
        assert_eq!(
            libs,
            vec![
                PathBuf::from("/home/player/.local/share/Steam"),
                PathBuf::from("/mnt/games/SteamLibrary"),
            ]
        );

        let candidates = poe2_client_txt_candidates(&libs);
        assert_eq!(candidates.len(), 4);
        assert!(
            candidates[0].ends_with(
                "compatdata/2694490/pfx/drive_c/users/steamuser/Documents/My Games/Path of Exile 2/logs/Client.txt"
            )
        );
    }

    #[test]
    fn builds_windows_steam_and_standalone_candidates() {
        let libs = vec![PathBuf::from(r"D:\SteamLibrary")];
        let profile = PathBuf::from(r"C:\Users\Player");
        let candidates = poe2_windows_client_txt_candidates(&libs, Some(&profile));
        assert!(candidates.len() >= 4);
        assert!(
            candidates
                .iter()
                .any(|p| p.to_string_lossy().contains("SteamLibrary"))
        );
        assert!(
            candidates
                .iter()
                .any(|p| p.to_string_lossy().contains("Grinding Gear Games"))
        );
        assert!(
            candidates
                .iter()
                .any(|p| p.to_string_lossy().contains("My Games"))
        );
    }
}
