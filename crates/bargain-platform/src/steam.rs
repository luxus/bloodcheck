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

/// Discovers candidate PoE 2 `Client.txt` paths from standard Linux Steam locations.
#[must_use]
pub fn discover_poe2_client_txt() -> Vec<PathBuf> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let vdf_paths = [
        home.join(".local/share/Steam/steamapps/libraryfolders.vdf"),
        home.join(".steam/steam/steamapps/libraryfolders.vdf"),
    ];

    let mut libraries = Vec::new();
    for path in vdf_paths {
        let Ok(file) = File::open(&path) else {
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
    poe2_client_txt_candidates(&libraries)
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
}
