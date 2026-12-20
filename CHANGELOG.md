# Changelog

All notable changes to `bargain_poe2` will be documented in this file.

## [0.1.0] - 2026-12-20

First local release of `bargain_poe2`, a native Linux/Wayland Path of Exile 2 price checker written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

### Added

- **Wayland Layer-Shell Overlay (`bargain-overlay`):** Cursor-anchored popup on Hyprland (with generic `zwlr_layer_shell_v1` fallback), mini toast for missing items, Hold-to-Peek and Keep-Open modes, dynamic scrolling modifier list, scrollbars in Settings, wheel/keyboard navigation, and headless `preview` renderer (`cpu_boot`) for offscreen PNG inspection.
- **Safe Item Copy & Gamescope Bridge (`bargain-platform`):** `/dev/uinput` copy injection (`Ctrl+Alt+C` / `Ctrl+C` with modifier hygiene), host Wayland + nested Gamescope XWayland clipboard bridge, sentinel polling, and optional clipboard restore.
- **PoE 2 Parser & Smart Pre-Selection (`bargain-parser`):** Pure Rust parser with embedded `trade2_stats.json` (plus 24h sync from GGG), modifier origin badges (`ENCH`, `IMP`, `RUNE`, `FRAC`, `DESC`, `EXP`), multiline & `Local`/`Global`/slot qualifiers, `reduced`/`increased` sign flip, `-ies`/`-es` singularization, prefix/suffix sorting with empty slot pseudo filters, and configurable Smart/All/None mod pre-selection.
- **Filter Controls & Instant Buyout:** Compact 3-state Include/Exclude (`+`/`−` / `NOT` group) modifier toggles, searchable fixed unique mods, inline `Base`/`ilvl`/`Req`/`Corrupted`/`AR`/`EV`/`ES` chips (editable when active), `Search` and `Browser` buttons below modifiers, `Instant` status toggle and **Craft of Exile (PoE 2)** (`CoE`) button in footer, delayed or manual search modes, relative listing ages, and **Hideout** instant-buyout travel button with buyout detection (`fee` / `method: "securable"`).
- **Economy Cache (`bargain-trade`):** Combined `poe.ninja` + `poe2scout` cache synced on startup and every 24h with sparkline trend labels, volume descriptions, and Ange's Currency Exchange hint for pure currency items.
- **Trade API Client & Auth:** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, Cloudflare challenge detection (`403` → `Open in Browser` with pre-filled `?q=` URL), passive `X-Rate-Limit-Rules` session auth detection, `0700`/`0600` credential store, and 1-click **Paste cURL** import.
- **Chrome Native Messaging Sync Extension (`extensions/chrome-sync/`):** Local-only Manifest V3 extension (`io.bargain_poe2.sync`, pinned ID `njojiklbnfmncafiljlmjdgdamanbmhf`) that auto-syncs `POESESSID`, `cf_clearance`, and `User-Agent` from Chrome/Chromium/Brave via stdio framing with zero open ports or external servers, plus `bargain_poe2 install-chrome-host`.
- **Global Shortcuts & Tray:** 3 configurable global shortcuts (Hold, Keep Open, Settings) via Hyprland IPC dynamic binds (consuming PoE 2 chords so the game doesn't act on them), passive `evdev`, XDG Desktop Portal, or manual CLI triggers; StatusNotifierItem (SNI) tray with clipboard price check and live league display; opt-in `Client.txt` watcher.
