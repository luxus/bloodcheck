# Vein

**Vein — PoE 2 Price Checker written in Blood.**

A native GPU overlay for **Linux** (Wayland / Hyprland) and **Windows**,
written in [Blood](https://github.com/anomalyco/blood) (`v0.0.23`) with the
`pkg/ui` retained-mode toolkit. No Electron, no WebView, no .NET, no automated
trading.

Live Blood-WASM demo & downloads: **https://vein.luxus.ai**

`vein` reads a PoE 2 item from the clipboard, parses it, builds a
conservative `trade2` query, fetches listings, and shows a compact overlay HUD
with the price distribution and the cheapest sellers.

## Status (`v0.8.0`)

Vein is a native overlay HUD with:

- clipboard price check on start (`Ctrl+C` the item in game, then open the overlay),
- `search` + `fetch` against the official `trade2` API, with Cloudflare/401/429
  detection, the GGG rate-limit policy, and hermetic mock-HTTP tests (`vein_trade/mock_http_tests.blood`),
- a multi-screen `pkg/ui` shell (**`F1` Price**, **`F2` Search**, **`F3` Settings**,
  **`F4` Wealth**, plus **Guide** / Awakening onboarding ritual and **Themes** signature preview):
  - **Price**: header/chips, defence/weapon/waystone rows, Smart Preselect v2 modifier/pseudo rows with tier/min/max and Smart Relax, check history strip, price range, hideout travel, listings, URL,
  - **Search**: `pkg/fuzzy` name/base lookup with categories, economy refresh, and auto-focus,
  - **Settings**: General, Appearance, Shortcuts, Chat Commands, Regex Hotkeys, and PoE 2 Account,
  - **Wealth**: local wealth snapshots, sparkline net-worth history, character sync, and honest PoE 2 Stash API status banner,
  - **Guide**: Awakening intro ritual + 4-step onboarding wizard (Session, League, Behavior, Shortcuts),
  - **Themes**: Vein Crimson Signature obsidian-and-crimson preview card,
- **Telemetry & Whisper Mini-HUD**: live `Client.txt` zone timer, runs/hr, Lv/hr, div/hr, deaths, AFK/paused badges, zone/waystone reminder bar, and newest-first quick-reply whisper HUD,
- **Gamepad & Sidekick-style shortcuts**: Linux evdev & Windows XInput controller support with configurable deadzone/chord and contextual button hints; opt-in `right_click_exclude_mod` (default `false`), stash-tab scrolling (`stash_scroll_enabled` / `stash_scroll_reverse`), `hotkey_find_item`, `hotkey_open_wiki`, `hotkey_open_coe`, `waystone_regex`, and compact listings,
- transparent click-through `300×340` startup splash HUD with pulsing red V-fissure heartbeat glow and dripping blood,
- 10-language PoE 2 parsing (`en`, `de`, `fr`, `es`, `pt`, `ru`, `ja`, `ko`, `th`, `cmn-Hant`) and 14 cached core currency icons,
- `F1`–`F4` screen switching, `PageUp`/`PageDown` cycling, `F6` copy browser URL, `S` search, `B` open browser, `E`/`X` secondary action, `Esc` close,
- settings persisted to `~/.config/vein/settings.json` (Windows: `%APPDATA%\vein\settings.json`) and loaded on start,
- global hotkeys and native system tray on both Windows (`WH_KEYBOARD_LL` + Win32 tray) and Linux (Hyprland `zwlr_layer_shell_v1` overlay + `StatusNotifierItem` tray),
- companion Chrome MV3 extension (`extensions/chrome-sync/`) and native messaging host (`vein-chrome-sync`, `io.vein.sync`) for local-only session cookie sync.

Footprint on the reference Hyprland/NVIDIA host: **~6.5 MiB** release binary
(incl. bundled UI host), **~135–140 MiB** RSS with the NVIDIA Vulkan ICD selected.
Default Vulkan discovery loads every Mesa ICD (llvmpipe/LLVM) and lands higher; set
`VK_ICD_FILENAMES` to the NVIDIA ICD in the launcher if that matters.

Remaining upstream `pkg/ui` platform gaps (Wayland horizontal scroll,
per-rect click-through, `UI_CAP_ICONS`, AT-SPI2, and `pkg/ui/desktop` on Linux)
are tracked in `docs/blood-ui-gaps.md`.

## Windows Install

Download **`vein-<version>-windows-x86_64-setup.exe`** from [GitHub Releases](https://github.com/luxus/vein/releases) or [vein.luxus.ai](https://vein.luxus.ai):

- Installs cleanly per user without UAC to `%LOCALAPPDATA%\Programs\Vein` (or `C:\Program Files\Vein` for all users via the dialog),
- Creates Start Menu and optional Desktop shortcuts with the multi-size `vein.ico` icon, plus an optional Windows autostart entry,
- Keeps user data cleanly separated from program files (`%APPDATA%\vein\` for settings/credentials/Chrome Sync manifest, `%LOCALAPPDATA%\vein\cache\` for economy/stats/icons),
- Supports silent in-app self-updates and clean uninstallation (asks before deleting settings/cache, defaulting to Keep).

A portable `vein-<version>-windows-x86_64.zip` archive is also published on every release.

## NixOS / Flake Install

```nix
# In your NixOS flake inputs:
vein.url = "github:luxus/vein/v0.8.0";

# In environment.systemPackages or home.packages:
inputs.vein.packages.${pkgs.system}.default
```

Or try it directly without modifying your system config:

```sh
nix run --accept-flake-config github:luxus/vein
```

Installs `vein`, `vein-chrome-sync`, bundled `data/` (including `ee2_parity.json` and `smart_rules.json`), fonts, Chrome sync extension, `share/applications/vein.desktop`, and hicolor icons.

### Binary Cache (Cachix)

Prebuilt `x86_64-linux` packages are pushed automatically to [`luxus.cachix.org`](https://app.cachix.org/cache/luxus) by GitHub Actions on every push to `main` and every release tag.

With the Cachix CLI:

```sh
cachix use luxus
```

Or declaratively in your NixOS configuration:

```nix
nix.settings = {
  extra-substituters = [ "https://luxus.cachix.org" ];
  extra-trusted-public-keys = [
    "luxus.cachix.org-1:eW/nJy5bZow2D3wf59qy7a9mfiZNjshIK/BozwgIlLU="
  ];
};
```

`flake.nix` also declares `luxus.cachix.org` in `nixConfig`, so `--accept-flake-config` picks it up automatically.

## Build

Requirements:

- **Using Nix (recommended):** run `nix develop path:.` (powered by
  [`grisetio/blood-nix`](https://github.com/grisetio/blood-nix) pinned to
  `40f6e6e`), which supplies Blood **`v0.0.23`**, `blood-ui` (`wgpu-native`
  `v29.0.1.1`), Clang, `lld`, and all Linux GUI development libraries
  automatically.
  - Note: if your host `PATH` has an older `blood` (e.g. `0.0.22`), always run
    builds and checks inside `nix develop path:.`.
- Without Nix:
  - Blood **`v0.0.23`** compiler (`pkg/ui` is vendored under `blood/vendor/ui`),
  - Clang 19+ and the development packages for Wayland, XCB (xcb + xcb-randr),
    xkbcommon, FreeType, Fontconfig (and HarfBuzz for text),
  - `wgpu-native` v29 headers and library via `VEIN_WGPU_PREFIX` (default
    `~/.local/wgpu-native`) or split `VEIN_WGPU_INCLUDE` / `VEIN_WGPU_LIB`.

```sh
nix develop path:.
just vein-app          # -> blood/target/vein
just vein-chrome-sync  # -> blood/target/vein-chrome-sync
just run
./blood/target/vein --show       # open a screen directly (starts hidden in tray by default)
./blood/target/vein --settings
./blood/target/vein --search
./blood/target/vein --guide
./blood/target/vein --themes

# no display/GPU required:
wl-paste | ./blood/target/vein --headless
./blood/target/vein --json --demo
./blood/target/vein --headless --item item.txt

# offscreen pkg/ui snapshots (no OS window):
./blood/target/vein --headless-shot /tmp/settings.png --settings
./blood/target/vein --headless-shot /tmp/search.png --search
./blood/target/vein --headless-all /tmp/shots   # price/search/settings/guide/themes PNGs
```

`blood/scripts/ui-cc.sh` wraps the host compiler: it expands Blood's response
files, replays `NIX_CFLAGS_COMPILE` on Nix, and locates `wgpu-native` (either
`blood-ui`'s split `VEIN_WGPU_INCLUDE`/`VEIN_WGPU_LIB` or `VEIN_WGPU_PREFIX`)
and XCB. On a regular Linux distribution with headers in the system paths,
`BLOOD_CC=clang` also works.

Data files (`blood/vein_app/data/*.json`, `*.ndjson`, `*.png`, `locales/*.json`)
are read from `VEIN_DATA`, `blood/vein_app/data`, `vein_app/data`, or `data`.
`just install PREFIX=~/.local` installs the binaries, data, fonts, Chrome
extension, desktop entry, and icons.

## Checks

Run inside `nix develop path:.`:

```sh
just blood-check       # type-check + strict lint (incl. vein_web_ui)
just blood-dead        # dead-code audit (Wave 2 guards-hardener)
just blood-test        # unit tests, pkg/verify proofs, mock-HTTP & @budget suites
just blood-guards      # repo guardrails + dependency budget
just ci                # all of the above
bash site/wasm/build.sh        # rebuild + zero-import verify vein-web.wasm & vein-ui.wasm
(cd site && npm run typecheck) # TypeScript check for vein.luxus.ai
nix build path:.#default       # full hermetic Nix package build
```

## Layout

| Path | Contents |
|---|---|
| `blood/vein_app` | native overlay entry point (`main.blood`), UI views, FX, onboarding, telemetry, wealth, and price-check state |
| `blood/vein_overlay` | pure overlay logic (`query_builder`, `filter_state`, `smart_relax`, `item_search`, `market_analysis`, `@budget` tests) |
| `blood/vein_trade` | `trade2` client, models, credentials, `poe2scout`, economy cache, wealth snapshots, updater, mock-HTTP tests |
| `blood/vein_platform` | settings, hotkeys, gamepad (evdev/XInput), geometry, Steam discovery, `Client.txt` tailing, SNI/Win32 tray |
| `blood/vein_core` | item parser, 10-language locale engine, stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones, telemetry |
| `blood/vein_tool` | repository guardrails (`guards.blood`), dependency budget (`dep_budget.blood`), stat alias sync (`sync_stats.blood`) |
| `blood/vein_chrome_sync` | standalone Chrome Native Messaging host (`io.vein.sync`) for Linux Unix socket / Windows Named Pipe IPC |
| `blood/vein_web_ui` | 1:1 `pkg/ui/web` Blood-WASM overlay compiled to `site/public/vein-ui.wasm` (zero host imports) |
| `blood/promo_video` | deterministic 10s 1080p60 showcase video generator |
| `blood/vendor/ui`, `blood/vendor/abi` | vendored `pkg/ui` (retained UI, Wayland/X11/Win32/web host, wgpu) and `abi` from Blood `v0.0.23` (`f3fc22cb`) + Wave 1/2 backports |
| `extensions/chrome-sync` | Manifest V3 companion Chrome extension for local cookie sync |
| `site/` | Blood-WASM engines (`site/wasm` → `vein-web.wasm`, `vein_web_ui` → `vein-ui.wasm`) and Cloudflare Workers showcase (`vein.luxus.ai`) |
| `docs/blood-ui-gaps.md` | migration ledger, backport log, and remaining `pkg/ui` platform gaps |
| `docs/button-logic.md` | verified map of screens, controls, and real Blood `Msg` handlers |

## License

MIT. See `LICENSE` (if present) or the repository metadata.
