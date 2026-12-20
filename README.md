# bargain_poe2

Native Path of Exile 2 price checker for Linux (Wayland / Hyprland & `zwlr_layer_shell_v1`) written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

No Electron, no Tauri/WebKitGTK, no .NET — pure Rust with strict crate boundaries and zero automated trading.

## Features

- **In-Game Price-Check Overlay (`bargain_poe2`):** Wayland layer-shell popup positioned at the cursor on Hyprland (with generic `zwlr_layer_shell_v1` fallback for Sway/River/Niri). Defaults to **Instant Buyout** (`securable`) listings, with one-click switching between `Instant`, `All Online`, `Online`, and `Any`.
- **Safe Item Copy:** `/dev/uinput` `Ctrl+C` injection with modifier hygiene, host Wayland (`arboard` `wayland-data-control`) + nested Gamescope XWayland (`x11rb`) clipboard bridge, sentinel polling, and optional clipboard restore.
- **PoE 2 Parser (`bargain-parser`):** Pure Rust parser with embedded `trade2_stats.json`, modifier origin badges (`IMP`, `RUNE`, `FRAC`, `DESC`, `ENCH`, `EXP`), weapon DPS / armour / waystone / gem extraction, and `Client.txt` event parsing.
- **Trade API Client (`bargain-trade`):** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, `poe2scout` history, Cloudflare challenge detection (`403` → `"Open in Browser"` with pre-filled `?q=` query URL), and `0700`/`0600` credential storage.
- **1-Click cURL Credential Import:** Copy any `pathofexile.com` request from your normal browser (**F12 → Network → Copy as cURL**) and click **Paste cURL** in Settings (or run `bargain_poe2 import-curl --clipboard`). No embedded WebView or remote-debugging browser flags that trigger Cloudflare loops.
- **Unified Settings Window & System Tray:** `anomaly-rune-ui` settings window (`Trade League` picker, **Paste cURL** button, masked `POESESSID`/`cf_clearance` fields, `Listing status` segmented control, `Client.txt` auto-discovery, Hyprland bind copy, dark/light toggle) and StatusNotifierItem (SNI) tray icon.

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

## Authentication & Cloudflare Setup

`bargain_poe2` does not embed a WebView or launch Chrome with `--remote-debugging-port` (which triggers Cloudflare Turnstile loops). Instead, use your normal browser session:

1. Open `https://www.pathofexile.com/trade2` in your normal browser, sign in, and pass Cloudflare normally.
2. Open DevTools (`F12`) → **Network**, right-click any `pathofexile.com` request → **Copy as cURL**.
3. Click **Paste cURL** in Settings (`bargain_poe2 --open-settings`) or on a `403`/`401` banner — or run:

```bash
bargain_poe2 import-curl --clipboard
```

`bargain_poe2` extracts `POESESSID`, `cf_clearance`, and `User-Agent`, stores them with mode `0600` under `$XDG_STATE_HOME/bargain_poe2/credentials.json`, and immediately reloads leagues. You can also paste cookies manually in Settings.

If GGG returns HTTP `403` (Cloudflare challenge), the overlay offers both **Paste cURL** and **Open in Browser** (opening the prepared `trade2` URL with `?q=` filters pre-filled).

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
bargain_poe2 import-curl --clipboard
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
