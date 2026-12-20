# bargain_poe2

Native Path of Exile 2 price checker for Linux (Wayland / Hyprland & `zwlr_layer_shell_v1`) written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

No Electron, no Tauri/WebKitGTK, no .NET — pure Rust with strict crate boundaries and zero automated trading.

## Features

- **In-Game Price-Check Overlay (`bargain_poe2`):** Wayland layer-shell popup positioned at the cursor on Hyprland (with generic `zwlr_layer_shell_v1` fallback for Sway/River/Niri).
- **Safe Item Copy:** `/dev/uinput` `Ctrl+C` injection with modifier hygiene, host Wayland (`arboard` `wayland-data-control`) + nested Gamescope XWayland (`x11rb`) clipboard bridge, sentinel polling, and optional clipboard restore.
- **PoE 2 Parser (`bargain-parser`):** Pure Rust parser with embedded `trade2_stats.json`, modifier origin badges (`IMP`, `RUNE`, `FRAC`, `DESC`, `ENCH`, `EXP`), weapon DPS / armour / waystone / gem extraction, and `Client.txt` event parsing.
- **Trade API Client (`bargain-trade`):** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, `poe2scout` history, Cloudflare challenge detection (`403` → `"Open in Browser"` fallback), and `0700`/`0600` credential storage.
- **Live `Client.txt` Watcher & Whisper Templates:** EOF-start incremental tailing with rotation/truncation handling and symlink refusal. Tracks current zone, focus state, and recent incoming trade whispers with one-click clipboard-only reply templates (`Invite`, `1 min`, `Sold`, `Thanks`).
- **Unified Settings Window & System Tray:** `anomaly-rune-ui` settings window (`Trade League` picker, masked `POESESSID`/`cf_clearance` fields, `Client.txt` auto-discovery, Hyprland bind copy, dark/light toggle, activity/whispers) and StatusNotifierItem (SNI) tray icon.

## NixOS Setup

Ensure `/dev/uinput` is writable by your user (for `Ctrl+C` copy injection):

```nix
hardware.uinput.enable = true;
users.users.<you>.extraGroups = [ "uinput" ];
```

Verify permissions with `test -w /dev/uinput`.

## Hyprland Integration

Recommended reliable trigger (works without XDG portal shortcut quirks):

```ini
bind = CTRL, D, exec, bargain_poe2 trigger price-check
```

## Manual Auth / Cloudflare Setup (v1)

`bargain_poe2` does not embed a browser or bypass anti-bot challenges. Copy `POESESSID`, optional `cf_clearance`, and your browser `User-Agent` into the Settings window (`bargain_poe2 --open-settings`). Credentials are saved locally with mode `0600` under `$XDG_STATE_HOME/bargain_poe2/credentials.json`, and app preferences under `$XDG_CONFIG_HOME/bargain_poe2/settings.json`.

If GGG returns HTTP `403` (Cloudflare challenge), the overlay shows a banner with a button that opens the prepared `trade2` URL directly in your default browser via `xdg-open`.

## Usage & CLI

Run inside the Nix devshell (`nix develop` or `direnv allow`):

```bash
# Start background daemon (tray + IPC socket + Client.txt watcher)
bargain_poe2

# Preview overlay popup offline with a sample rare item
bargain_poe2 --demo-item

# Open Settings window directly
bargain_poe2 --open-settings

# Trigger actions on a running daemon
bargain_poe2 trigger price-check
bargain_poe2 trigger toggle
bargain_poe2 trigger ping
bargain_poe2 trigger quit

# CLI utilities
bargain_poe2 parse --file /home/player/item.txt
bargain_poe2 search --league Standard --file /home/player/item.txt
bargain_poe2 probe
```

## Architecture

| Crate | Responsibility |
| --- | --- |
| `bargain-parser` | Pure Rust PoE 2 item parser, stat matcher, `Client.txt` parser, and whisper reply templates. Zero OS/network/UI deps. |
| `bargain-trade` | `trade2` API client, header-driven rate limiter, `poe2scout`, `0600` credential store, Cloudflare detection. |
| `bargain-platform` | Hyprland IPC, compositor classification, `/dev/uinput`, Wayland + Gamescope X11 clipboard bridge, trigger IPC, `Client.txt` tailer, Steam discovery, `0600` settings store. |
| `bargain-overlay` | `bargain_poe2` binary (`anomalyco/rune` + `anomaly-rune-ui` overlay, settings window, SNI tray, background worker). |

## Verification

```bash
nix develop path:. --no-write-lock-file --command just ci
```

Runs Python unit tests, dependency budget check (`scripts/check_dep_budget.py`), structural/threading guardrails (`scripts/check_guards.py`), `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo nextest` (or `cargo test`), and doc tests.
