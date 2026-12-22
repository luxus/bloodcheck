# bargain_poe2

Native Path of Exile 2 price checker for **Linux** (Wayland / Hyprland, KDE, GNOME, Sway & `zwlr_layer_shell_v1`) and **Windows** written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

No Electron, no Tauri/WebKitGTK, no .NET — pure Rust with strict crate boundaries and zero automated trading.

## Screenshots

| Rare Item (`PRE`/`SUF`, Tier Badges & `Hideout`) | Unique Item (`poe2scout` Sparkline & Fixed/NOT Mods) |
| :---: | :---: |
| <img src="docs/screenshots/rare-item.png" width="420" alt="Rare item price check popup" /> | <img src="docs/screenshots/unique-item.png" width="420" alt="Unique item price check popup" /> |

| Currency (`poe.ninja` 7d Trend & Ange's Exchange) | Quick Item Search (`Ctrl+Space`) |
| :---: | :---: |
| <img src="docs/screenshots/currency.png" width="420" alt="Currency price check popup" /> | <img src="docs/screenshots/item-search.png" width="420" alt="Quick Item Search overlay" /> |

| Tabbed Settings (`v0.2.0`, 47 OpenCode Themes & Shortcuts) |
| :---: |
| <img src="docs/screenshots/settings.png" width="680" alt="bargain_poe2 Settings window" /> |

## Features

- **In-Game Price-Check Overlay (`bargain_poe2`):** Cursor-anchored popup positioned via Hyprland IPC / generic `zwlr_layer_shell_v1` on Linux and per-monitor DPI-aware Win32 bounds on Windows. Grows upward when search results arrive, right-aligns listing prices with lazy cached `web.poecdn.com` / `assets.poe.ninja` currency and item icons, shows `Q+20%` normalization and `Wiki`/`poe2db`/`CoE` header links (toggleable), defaults to **Instant Buyout** (`securable`) listings with **Hideout** travel buttons, and displays a brief `No item` mini-toast when nothing is hovered.
- **Quick Item Search (`Ctrl+Space`):** Instant offline search across cached `poe.ninja` and `poe2scout` economy items and uniques with category filters, 7d sparklines, and direct `Trade`/`Wiki`/`db` links.
- **Smart Preselect v2 & PoE 2 Parser (`bargain-parser`):** Pure Rust parser with embedded `trade2_stats.json` (plus 24h sync), modifier origin/tier badges (`ENCH`, `IMP`, `RUNE`, `FRAC`, `DESC`, `EXP`, `T1`–`T8`), prefix/suffix sorting with empty affix pseudo filters, **tier-aware Smart pre-selection** (prioritizing `T1`/`T2`, practical pseudo thresholds, fractured-base focus, skipping Waystone explicits and jewellery implicits, `NegativeRoll` max-bound filling, duplicate stat-ID `count(min: 1)` groups), 3-state Include/Exclude (`NOT`) filters, editable min-max `AR`/`EV`/`ES`/`ilvl`/`Req` ranges, rarity chips, waystone danger badges, and anointment oil costs.
- **47 OpenCode Color Themes:** Built-in OpenCode palettes with a searchable keyboard-navigable theme selector under **Settings → General**.
- **Chat Commands & Regex Hotkeys:** Configurable in-game chat macros (`/hideout`, `/leave`, `@last`, etc.) and stash/map regex paste hotkeys bound directly in Settings.
- **Cross-Platform Copy & Global Hotkeys:**
  - **Linux:** Hyprland IPC dynamic binds (consuming PoE 2 chords so the game doesn't act on them), passive `evdev`, XDG Desktop Portal, or manual CLI triggers; `/dev/uinput` copy injection with modifier hygiene; host Wayland + nested Gamescope XWayland clipboard bridge.
  - **Windows:** Dedicated `WH_KEYBOARD_LL` global hook (PoE 2 focus-gated, consumes chords, live reload, hold-to-peek release), `SendInput` copy/paste/chat injection, native Win32 clipboard, UIPI Administrator detection, and local Named Pipe IPC (`\\.\pipe\bargain_poe2_ipc`).
- **Economy Cache & Trade API Client (`bargain-trade`):** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, cached `poe.ninja` + `poe2scout` pricing and sparklines (synced on start & every 24h), Cloudflare challenge detection (`403` → **Open in Browser** with pre-filled `?q=` URL), passive session auth detection via `X-Rate-Limit-Rules`, and `0700`/`0600` credential storage.
- **Local Chrome Cookie Sync & Paste cURL:** Local-only Manifest V3 extension (`extensions/chrome-sync/`, Native Messaging host `io.bargain_poe2.sync`) automatically syncing `POESESSID`, `cf_clearance`, and `User-Agent` from Chrome/Chromium/Brave (and Edge on Windows) with zero external servers or open TCP ports, plus 1-click **Paste cURL**.
- **Auto-Updater:** GitHub Releases checker with pure-Rust SHA-256 verification and atomic in-place updates for Linux `AppImage` and Windows portable `.exe` builds.

## Installation & Setup

### Linux (NixOS / Wayland)

Download the `AppImage` or portable `.tar.gz` from [GitHub Releases](https://github.com/luxus/bargain_poe2/releases), or run from source inside the Nix devshell.

Ensure `/dev/uinput` is writable by your user (for `Ctrl+Alt+C` copy injection), and optionally join `input` for cross-compositor global shortcuts (`evdev`):

```nix
hardware.uinput.enable = true;
users.users.<you>.extraGroups = [ "uinput" "input" ];
```

Verify permissions with `test -w /dev/uinput`.

### Windows

1. Download `bargain_poe2-v0.2.0-windows-x86_64.zip` (portable binary + README + Chrome sync extension) or the standalone `bargain_poe2-v0.2.0-windows-x86_64.exe` from [GitHub Releases](https://github.com/luxus/bargain_poe2/releases).
2. Run `bargain_poe2.exe` — it starts in the system tray with the `WH_KEYBOARD_LL` focus-gated global hotkey hook active.
3. **Administrator / UIPI note:** If Path of Exile 2 is running as Administrator, Windows blocks `SendInput` from non-elevated processes. Run `bargain_poe2.exe` as Administrator as well (you can verify status with `bargain_poe2.exe probe`).
4. Optional Chrome/Edge/Brave cookie sync: run `bargain_poe2.exe install-chrome-host` (registers per-user `HKCU` Native Messaging keys) and load `extensions/chrome-sync/` as an unpacked extension.

## Global Shortcuts

`bargain_poe2` ships **4 configurable shortcuts** editable directly inside **Settings → Shortcuts**:

| Shortcut | Default | Behavior |
| --- | --- | --- |
| **Price Check (Hold)** | `Ctrl+D` | Hold to peek prices; releasing the shortcut hides the popup unless you click inside it (or press **Hold · Pin**). |
| **Price Check (Keep Open)** | `Ctrl+Alt+D` | Opens the popup and keeps it open until dismissed (`Esc` or outside click). |
| **Item Search** | `Ctrl+Space` | Opens quick Item Search over cached economy items and uniques. |
| **Open Settings** | `Ctrl+Alt+S` | Opens the Settings window from anywhere. |

Shortcut backends (selectable under **Settings → Shortcuts → Shortcut backend**):

- **Auto (default):**
  - **Linux:** Registers dynamic Hyprland IPC binds (consuming chords so PoE 2 never sees them), otherwise uses a passive `evdev` listener across KDE/GNOME/Sway, falling back to XDG Desktop Portal.
  - **Windows:** Installs a dedicated `WH_KEYBOARD_LL` hook thread that only intercepts game chords when Path of Exile 2 is focused (with live reload).
- **Portal (Linux):** Uses the XDG Desktop Portal `GlobalShortcuts` interface (restart after editing chords).
- **Manual:** Disables built-in global listeners so you can invoke CLI triggers yourself, e.g. on Hyprland:

```ini
bind = CTRL, D, exec, bargain_poe2 trigger price-check
bind = CTRL, SPACE, exec, bargain_poe2 trigger item-search
bind = CTRL ALT, S, exec, bargain_poe2 trigger settings
```

## Authentication & Cloudflare Setup

`bargain_poe2` does not embed a WebView or launch Chrome with `--remote-debugging-port` (which triggers Cloudflare Turnstile loops). Instead, use your normal browser session via the local **Chrome Sync extension** or **Paste cURL**:

### Option A: Chrome Native Messaging Sync (recommended)

1. Run `bargain_poe2 install-chrome-host` to register `io.bargain_poe2.sync.json`.
2. Open `chrome://extensions`, enable **Developer mode**, and **Load unpacked** → `extensions/chrome-sync/`.
3. Sign in on `https://www.pathofexile.com/trade2` — `POESESSID`, `cf_clearance`, and `User-Agent` sync automatically whenever cookies change.

### Option B: 1-Click Paste cURL

1. Open `https://www.pathofexile.com/trade2` in your normal browser, sign in, and pass Cloudflare normally.
2. Open DevTools (`F12`) → **Network**, right-click any `pathofexile.com` request → **Copy as cURL**.
3. Click **Paste cURL** in Settings (`bargain_poe2 --open-settings`) or on a `403`/`401` banner — or run:

```bash
bargain_poe2 import-curl --clipboard
```

`bargain_poe2` extracts `POESESSID`, `cf_clearance`, and `User-Agent`, stores them privately under your OS config/state directory (`0700`/`0600` on Unix), and immediately reloads leagues.

If GGG returns HTTP `403` (Cloudflare challenge), the overlay offers both **Paste cURL** and **Open in Browser** (opening the prepared `trade2` URL with `?q=` filters pre-filled).

## Usage & CLI

```bash
# Start background daemon (tray + IPC + hotkey listener)
bargain_poe2

# Preview overlay popup offline with a sample rare item
bargain_poe2 --demo-item

# Open Settings window directly
bargain_poe2 --open-settings

# Trigger actions on a running daemon
bargain_poe2 trigger price-check
bargain_poe2 trigger item-search
bargain_poe2 trigger toggle
bargain_poe2 trigger settings
bargain_poe2 trigger ping
bargain_poe2 trigger quit

# CLI utilities
bargain_poe2 import-curl --clipboard
bargain_poe2 install-chrome-host
bargain_poe2 parse --file /home/player/item.txt
bargain_poe2 search --league Standard --file /home/player/item.txt
bargain_poe2 preview --view popup --out /home/player/preview.png --size 640x700 --scale 2  # debug builds
bargain_poe2 probe
```

## Architecture

| Crate | Responsibility |
| --- | --- |
| `bargain-parser` | Pure Rust PoE 2 item parser, stat matcher, Smart Preselect v2, pseudo stats, waystone/anoint analysis, and `Client.txt` parser. Zero OS/network/UI deps. |
| `bargain-trade` | `trade2` API client, header-driven rate limiter, `poe.ninja` / `poe2scout` economy cache, icon downloader, GitHub release auto-updater, credential store, Cloudflare detection. |
| `bargain-platform` | Cross-platform geometry/input/hotkey/IPC types, shared traits, `linux/` backends (Hyprland IPC, `/dev/uinput`, `evdev`, Gamescope X11 bridge, Unix socket), and `windows/` backends (`SendInput`, `WH_KEYBOARD_LL`, Win32 focus/DPI/elevation, Named Pipe). |
| `bargain-overlay` | `bargain_poe2` binary (`anomalyco/rune` + `anomaly-rune-ui` overlay, Item Search, 47 themes, tabbed Settings, tray, background workers, `platform_bridge`). |

## Verification

```bash
nix develop path:. --no-write-lock-file --command just ci
```

Runs Blood workspace checks, lints, `pkg/verify` formal model proofs and property tests (`blood/bargain_core/`), dependency budget and structural/threading guardrails (`blood/bargain_tool/`), `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo nextest` (or `cargo test`), and doc tests. GitHub Actions CI runs Blood checks/guards/FFI/Chrome-sync builds plus Rust checks on Linux and pure-Rust `fmt`, `clippy`, and `cargo test` on `windows-latest`.
