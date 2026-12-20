# bargain_poe2

Native Path of Exile 2 price checker for Linux (Wayland / Hyprland & `zwlr_layer_shell_v1`) written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

No Electron, no Tauri/WebKitGTK, no .NET — pure Rust with strict crate boundaries and zero automated trading.

## Screenshots

| Rare Item (`PRE`/`SUF`, `+`/`−` Filters & `Hideout`) | Unique Item (`poe2scout` Sparkline & Fixed/NOT Mods) |
| :---: | :---: |
| <img src="docs/screenshots/rare-item.png" width="380" alt="Rare item price check popup" /> | <img src="docs/screenshots/unique-item.png" width="380" alt="Unique item price check popup" /> |

| Currency (`poe.ninja` 7d Trend & Ange's Currency Exchange) |
| :---: |
| <img src="docs/screenshots/currency.png" width="380" alt="Currency price check popup" /> |

## Features

- **In-Game Price-Check Overlay (`bargain_poe2`):** Wayland layer-shell popup positioned at the cursor on Hyprland (with generic `zwlr_layer_shell_v1` fallback for Sway/River/Niri). Defaults to **Instant Buyout** (`securable`) listings with bordered **Hideout** travel buttons, footer `Instant` status toggle (`Instant` / `All Online` / `Online` / `Any`), **Craft of Exile (`CoE`)** export button, relative listing ages, and a brief `No item` mini-toast.
- **Safe Item Copy:** `/dev/uinput` copy injection with modifier hygiene, host Wayland (`arboard` `wayland-data-control`) + nested Gamescope XWayland (`x11rb`) clipboard bridge, sentinel polling, and optional clipboard restore.
- **PoE 2 Parser & Smart Pre-Select (`bargain-parser`):** Pure Rust parser with embedded `trade2_stats.json` (plus 24h sync), modifier origin badges (`ENCH`, `IMP`, `RUNE`, `FRAC`, `DESC`, `EXP`), prefix/suffix sorting with empty affix pseudo filters, smart mod pre-selection (`Smart` / `All` / `None`), 3-state Include/Exclude (`NOT`) filters, searchable fixed unique mods, inline editable `Base`/`ilvl`/`Req`/`Corrupted`/`AR`/`EV`/`ES` chips, and opt-in `Client.txt` event parsing.
- **Economy Cache & Trade API Client (`bargain-trade`):** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, cached `poe.ninja` + `poe2scout` pricing and sparklines (synced on start & every 24h), Cloudflare challenge detection (`403` → `"Open in Browser"` with pre-filled `?q=` query URL), passive session auth detection via `X-Rate-Limit-Rules`, and `0700`/`0600` credential storage.
- **Local Chrome Cookie Sync & Paste cURL:** Includes a local-only Manifest V3 Chrome extension (`extensions/chrome-sync/`, Native Messaging host `io.bargain_poe2.sync`) that automatically syncs `POESESSID`, `cf_clearance`, and `User-Agent` with zero external servers or open TCP ports. Also supports 1-click **Paste cURL** in Settings (or `bargain_poe2 import-curl --clipboard`).
- **Unified Settings Window & System Tray:** `anomaly-rune-ui` scrollable settings window (compact single-row `Trade League` picker, **Paste cURL**, masked `POESESSID`/`cf_clearance` fields, **3 configurable global shortcuts** with 3D `ShortcutRecorder` keycaps, search trigger/delay modes, economy cache status & force reload, dark/light toggle) and StatusNotifierItem (SNI) tray icon with clipboard price-check action.

## NixOS Setup

Ensure `/dev/uinput` is writable by your user (for `Ctrl+C` copy injection), and optionally join `input` for cross-compositor global shortcuts (`evdev`):

```nix
hardware.uinput.enable = true;
users.users.<you>.extraGroups = [ "uinput" "input" ];
```

Verify permissions with `test -w /dev/uinput`.

## Global Shortcuts

`bargain_poe2` ships **3 configurable shortcuts** editable directly inside **Settings → Shortcuts** (no compositor config file edits required on Hyprland, KDE, GNOME, or Sway):

| Shortcut | Default | Behavior |
| --- | --- | --- |
| **Price Check (Hold)** | `Ctrl+D` | Hold to peek prices; releasing the shortcut hides the popup unless you click inside it (or press **Hold · Pin**). |
| **Price Check (Keep Open)** | `Ctrl+Alt+D` | Opens the popup and keeps it open until dismissed (`Esc` or outside click). |
| **Open Settings** | `Ctrl+Alt+S` | Opens the Settings window from anywhere. |

Shortcut backends (selectable under **Settings → Shortcuts → Shortcut backend**):

- **Auto (default):** On Hyprland, registers dynamic IPC binds that consume the chord so PoE 2 never sees it. Otherwise uses a passive, non-grabbing `evdev` listener when `/dev/input/event*` keyboards are readable (live hot-reload across KDE/GNOME/Sway, automatically skips `bargain_poe2`'s own virtual keyboard). Falls back to XDG Desktop Portal if keyboards aren't readable.
- **Portal:** Uses the XDG Desktop Portal `GlobalShortcuts` interface (restart `bargain_poe2` after editing chords).
- **Manual:** Disables built-in global listeners so you can bind CLI triggers directly in your compositor config, e.g.:

```ini
bind = CTRL, D, exec, bargain_poe2 trigger price-check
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
bargain_poe2 trigger settings
bargain_poe2 trigger ping
bargain_poe2 trigger quit

# CLI utilities
bargain_poe2 import-curl --clipboard
bargain_poe2 install-chrome-host
bargain_poe2 parse --file /home/player/item.txt
bargain_poe2 search --league Standard --file /home/player/item.txt
bargain_poe2 preview --view popup --out /home/player/preview.png --size 520x780 --scale 2  # debug builds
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
