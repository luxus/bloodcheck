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

## Status

Vein is a native overlay HUD with:

- clipboard price check on start (`Ctrl+C` the item in game, then open the overlay),
- `search` + `fetch` against the official `trade2` API, with Cloudflare/401/429
  detection and the GGG rate-limit policy,
- a five-screen `pkg/ui` shell: **Price** (header/chips, defence row, Smart Preselect v2 modifier/pseudo rows with tier/min, price range, hideout requests, listings, URL),
  **Search** (name/base lookup with results and auto-focus), **Settings** (General, Shortcuts,
  Chat, Regex, Account), **Guide** (Awakening onboarding ritual), and **Themes**,
- transparent click-through `300×340` startup splash HUD with pulsing red V-fissure heartbeat glow and dripping blood,
- 10-language PoE 2 parsing (`en`, `de`, `fr`, `es`, `pt`, `ru`, `ja`, `ko`, `th`, `cmn-Hant`) and 14 cached core currency icons,
- `F5` refresh from the clipboard, `F6` copy the browser URL, `Esc` close,
- settings persisted to `~/.config/vein/settings.json` and loaded on start,
- global hotkeys and native system tray on both Windows (`WH_KEYBOARD_LL` + Win32 tray) and Linux (Hyprland `zwlr_layer_shell_v1` overlay + `StatusNotifierItem` tray).

Footprint on the reference Hyprland/NVIDIA host: **~6.5 MiB** release binary
(incl. bundled UI host), **~135–140 MiB** RSS with the NVIDIA Vulkan ICD selected.
Default Vulkan discovery loads every Mesa ICD (llvmpipe/LLVM) and lands higher; set
`VK_ICD_FILENAMES` to the NVIDIA ICD in the launcher if that matters.

Remaining upstream `pkg/ui` platform gaps (Wayland right-click / horizontal scroll,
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

- Using Nix (recommended): run `nix develop path:.` (powered by
  [`grisetio/blood-nix`](https://github.com/grisetio/blood-nix)), which supplies
  Blood **`v0.0.23`**, `blood-ui` (`wgpu-native` v29), Clang, `lld`, and all
  Linux GUI development libraries automatically.
- Without Nix:
  - Blood **`v0.0.23`** compiler (`pkg/ui` is vendored under `blood/vendor/ui`),
  - Clang 19+ and the development packages for Wayland, XCB (xcb + xcb-randr),
    xkbcommon, FreeType, Fontconfig (and HarfBuzz for text),
  - `wgpu-native` v29 headers and library via `VEIN_WGPU_PREFIX` (default
    `~/.local/wgpu-native`) or split `VEIN_WGPU_INCLUDE` / `VEIN_WGPU_LIB`.

```sh
just vein-app       # -> blood/target/vein
just run
./blood/target/vein --settings   # open a screen directly
./blood/target/vein --search
./blood/target/vein --guide
./blood/target/vein --themes

# no display/GPU required:
wl-paste | ./blood/target/vein --headless
./blood/target/vein --json --demo
./blood/target/vein --headless --item item.txt

# rune-headless-style UI snapshots (offscreen inside pkg/ui, no OS window):
./blood/target/vein --headless-shot /tmp/settings.png --settings
./blood/target/vein --headless-shot /tmp/search.png --search --tab 2
./blood/target/vein --headless-all /tmp/shots   # price/search/settings/guide/themes PNGs
```

`blood/scripts/ui-cc.sh` wraps the host compiler: it expands Blood's response
files, replays `NIX_CFLAGS_COMPILE` on Nix, and locates `wgpu-native` (either
`blood-ui`'s split `VEIN_WGPU_INCLUDE`/`VEIN_WGPU_LIB` or `VEIN_WGPU_PREFIX`)
and XCB. On a regular Linux distribution with headers in the system paths,
`BLOOD_CC=clang` also works.

Data files (`blood/vein_app/data/*.json`) are read from
`VEIN_DATA`, `blood/vein_app/data`, `vein_app/data`, or
`data`. `just install PREFIX=~/.local` installs the binary and data.

## Checks

```sh
just blood-check    # type-check + lint the whole Blood workspace
just blood-test     # unit tests, pkg/verify proofs
just blood-guards   # repo guardrails + dependency budget
just ci             # all of the above
```

## Layout

| Path | Contents |
|---|---|
| `blood/vein_app` | native overlay entry point (`main.blood`) and price-check state |
| `blood/vein_overlay` | pure overlay logic (`query_builder`, tests) |
| `blood/vein_trade` | `trade2` client, models, credentials, `poe2scout`, rate limiting |
| `blood/vein_platform` | settings, hotkeys, geometry, Steam discovery, `Client.txt` tailing |
| `blood/vein_core` | item parser, stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones |
| `blood/vendor/ui` | vendored `pkg/ui` (retained UI, Wayland/X11/Win32 host, wgpu) |
| `site/` | Blood-WASM engine (`site/wasm`, zero host imports) and Cloudflare Workers showcase (`vein.luxus.ai`) |
| `docs/blood-ui-gaps.md` | migration ledger and remaining `pkg/ui` platform gaps |
| `docs/button-logic.md` | every original button/handler mapped to its Blood destination |

## License

MIT. See `LICENSE` (if present) or the repository metadata.
