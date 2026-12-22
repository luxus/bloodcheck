# Changelog

All notable changes to `bargain_poe2` will be documented in this file.

## [0.2.1] - 2026-12-22

### Added

- **First-Run Setup Guide & Chrome Sync Links (`onboarding_view.rs`, #14):** Added an interactive **Setup Guide** modal popup with live step status badges (`POESESSID`, League, Shortcuts), a prominent close button, a `Setup Guide` reopen button in the Settings footer, Chrome Sync extension `.zip` download / setup guide / local folder buttons, and upgraded **Settings → Account** Chrome Sync controls.
- **Standalone Chrome Sync Release Artifact:** Added `bargain_poe2-chrome-sync.zip` + `.sha256` sidecar to the Windows job in `.github/workflows/release.yml`.
- **Windows `--console` Debug Flag:** Added an opt-in `--console` flag on Windows for daemon logging while keeping normal release launches silent.

### Fixed

- **No Windows CMD Window on Launch (#10):** Enabled `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` (enforced by `check_windows_gui_subsystem` in `scripts/check_guards.py`), attached to the parent console for CLI subcommands, and kept double-click launches silent.
- **Windows Economy & Stats Cache Paths (#11):** Resolved Windows cache directories via `LOCALAPPDATA` → `APPDATA` → `USERPROFILE\.cache` instead of requiring `XDG_CACHE_HOME`/`HOME`.
- **Windows Chrome Native Messaging Discovery (#12):** Auto-registered the `io.bargain_poe2.sync` native messaging manifest directly via Win32 `HKCU` Registry APIs (Chrome/Chromium/Edge/Brave/Vivaldi, zero `reg.exe` flash), stripped `\\?\` verbatim path prefixes, preserved existing `allowed_origins`, and accepted `--parent-window=<hwnd>` before `chrome-extension://.../`.
- **Hold `Ctrl+D` Flickering & Stuck Modifiers (#13):** Suppressed OS key-repeat events across bindings via `held_keys` and `WindowsHookTracker`, never consuming modifier presses/releases.
- **Quick Item Search (`Ctrl+Space`) Typing & Layout:** Fixed Windows text input focus with `rune_kit::TextInput` + `.preserve_focus_on_press(true)` + `tx.focus(...)`, widened the popup to `700×580` so full item names fit, replaced price text with aligned currency orb icons (prefetching common currency icons first), hid the `Trade` button for non-unique items (bought via Ange's exchange), and moved the active league into the footer to match the Price Checker popup.

## [0.2.0] - 2026-12-22

### Added

- **Native Windows Support (`bargain-platform/src/windows/`, `bargain-overlay/src/platform_bridge.rs`):** Win32 `SendInput` copy/paste/chat injector with held-modifier hygiene, dedicated `WH_KEYBOARD_LL` global hotkey hook (PoE 2 focus-gated, key consumption, hold-to-peek release, live reload), `GetForegroundWindow` + UIPI Administrator detection, per-monitor DPI-aware cursor placement, local Named Pipe IPC (`\\.\pipe\bargain_poe2_ipc`), Windows Steam/standalone `Client.txt` discovery, Windows Chrome/Edge/Brave Native Messaging registration, and `.exe` self-update detection.
- **Windows CI & Release Packaging:** Added `windows-check` job (`clippy -D warnings` + `cargo test`) in `.github/workflows/ci.yml` and `windows-x86_64` release build producing `bargain_poe2-v0.2.0-windows-x86_64.exe` and portable `.zip` (with Chrome sync extension) + `.sha256` sidecars in `.github/workflows/release.yml`.
- **Smart Preselect v2 (`bargain-parser`):** Tier-aware modifier scoring (`T1`/`T2` prioritized, `T4+` penalized), practical pseudo-stat auto-select thresholds (e.g. Ele Res `>= 45%`, Life `>= 60`, Mana `>= 70`, Chaos Res `>= 15%`, MS `>= 20%`), fractured Amulet/base focus, Waystone explicit skip, expanded caster/quiver/jewel priorities, `max_picks = 3`, and `NegativeRoll` / lower-is-better `max` bound filling.
- **Item Search, Icons, Themes & Extended Price-Check Controls:** Quick Item Search (`Ctrl+Space`), lazy cached `web.poecdn.com` / `assets.poe.ninja` WebP/PNG icons, 47 OpenCode color themes with searchable keyboard selector, Q20 normalization, unique delta rolls, waystone danger badges, anointment oil costs, duplicate stat-ID `count(min: 1)` groups, min-max `AR`/`EV`/`ES`/`ilvl`/`Req` ranges, rarity chips, dynamic browser URL sync, tabbed Settings with chat commands & regex hotkeys, and GitHub release auto-updater.

### Fixed

- **Parser & Popup Polish:** Parsed catalyst `Quality (...)` and Jewel/Charm/Flask header properties, skipped jewellery implicits and rare `ilvl` in Smart mode, fixed rare header height bloat, expanded popup upward on Search, and right-aligned listing price numbers with currency icons.

## [0.1.1] - 2026-12-20

### Fixed

- **Outside-Click Dismiss on Hyprland:** Activated the Wayland outside-press catcher via `handle.set_outside(...)` with a click-through hole matching the popup and multi-monitor support (`outside_all_outputs`), while keeping it disabled for the brief `NoItem` mini-toast.
- **Quick `Ctrl+D` Race Condition on Remote Keyboards:** Switched synthetic copy injection in `/dev/uinput` to non-colliding `RightCtrl` (keeping `LeftAlt` for EU `AltGr` compatibility) and added `modifier_settle_ms` / `post_key_ms` delays so a racing `LeftCtrl` release can no longer turn `Ctrl+Alt+C` into a bare `C` (Character Sheet).
- **Warning-Free Release Builds:** Gated preview-only demo fixtures and imports with `#[cfg(debug_assertions)]` so `--release` compiles with zero warnings.

## [0.1.0] - 2026-12-20

First release of `bargain_poe2`, a native Linux/Wayland Path of Exile 2 price checker written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

### Added

- **Wayland Layer-Shell Overlay (`bargain-overlay`):** Cursor-anchored popup on Hyprland (with generic `zwlr_layer_shell_v1` fallback), mini toast for missing items, Hold-to-Peek and Keep-Open modes, dynamic scrolling modifier list, scrollbars in Settings, wheel/keyboard navigation, and headless `preview` renderer (`cpu_boot`) for offscreen PNG inspection.
- **Safe Item Copy & Gamescope Bridge (`bargain-platform`):** `/dev/uinput` copy injection (`Ctrl+Alt+C` / `Ctrl+C` with modifier hygiene), host Wayland + nested Gamescope XWayland clipboard bridge, sentinel polling, and optional clipboard restore.
- **PoE 2 Parser & Smart Pre-Selection (`bargain-parser`):** Pure Rust parser with embedded `trade2_stats.json` (plus 24h sync from GGG), modifier origin badges (`ENCH`, `IMP`, `RUNE`, `FRAC`, `DESC`, `EXP`), multiline & `Local`/`Global`/slot qualifiers, `reduced`/`increased` sign flip, `-ies`/`-es` singularization, prefix/suffix sorting with empty slot pseudo filters, and configurable Smart/All/None mod pre-selection.
- **Filter Controls & Instant Buyout:** Compact 3-state Include/Exclude (`+`/`−` / `NOT` group) modifier toggles, searchable fixed unique mods, inline `Base`/`ilvl`/`Req`/`Corrupted`/`AR`/`EV`/`ES` chips (editable when active), `Search` and `Browser` buttons below modifiers, `Instant` status toggle and **Craft of Exile (PoE 2)** (`CoE`) button in footer, delayed or manual search modes, relative listing ages, and **Hideout** instant-buyout travel button with buyout detection (`fee` / `method: "securable"`).
- **Economy Cache (`bargain-trade`):** Combined `poe.ninja` + `poe2scout` cache synced on startup and every 24h with sparkline trend labels, volume descriptions, and Ange's Currency Exchange hint for pure currency items.
- **Trade API Client & Auth:** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, Cloudflare challenge detection (`403` → `Open in Browser` with pre-filled `?q=` URL), passive `X-Rate-Limit-Rules` session auth detection, `0700`/`0600` credential store, and 1-click **Paste cURL** import.
- **Chrome Native Messaging Sync Extension (`extensions/chrome-sync/`):** Local-only Manifest V3 extension (`io.bargain_poe2.sync`, pinned ID `njojiklbnfmncafiljlmjdgdamanbmhf`) that auto-syncs `POESESSID`, `cf_clearance`, and `User-Agent` from Chrome/Chromium/Brave via stdio framing with zero open ports or external servers, plus `bargain_poe2 install-chrome-host`.
- **Global Shortcuts & Tray:** 3 configurable global shortcuts (Hold, Keep Open, Settings) via Hyprland IPC dynamic binds (consuming PoE 2 chords so the game doesn't act on them), passive `evdev`, XDG Desktop Portal, or manual CLI triggers; StatusNotifierItem (SNI) tray with clipboard price check and live league display; opt-in `Client.txt` watcher.
