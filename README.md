# bloodcheck

Native Path of Exile 2 price checker for **Linux** (Wayland / Hyprland) and
**Windows**, written in [Blood](https://github.com/anomalyco/blood) with the
`pkg/ui` retained-mode toolkit. No Electron, no WebView, no .NET, no automated
trading.

`bloodcheck` reads a PoE 2 item from the clipboard, parses it, builds a
conservative `trade2` query, fetches listings, and shows a compact overlay HUD
with the price distribution and the cheapest sellers.

## Status

This is the Blood rewrite of `bloodcheck`. The app is a native overlay HUD with:

- clipboard price check on start (`Ctrl+C` the item in game, then open the overlay),
- `search` + `fetch` against the official `trade2` API, with Cloudflare/401/429
  detection and the GGG rate-limit policy,
- a five-screen `pkg/ui` shell: **Price** (header/chips, defence row, Smart Preselect v2 modifier/pseudo rows with tier/min, price range, hideout requests, listings, URL),
  **Search** (name/base lookup with results), **Settings** (General, Shortcuts,
  Chat, Regex, Account), **Guide**, and **Themes**,
- `F5` refresh from the clipboard, `F6` copy the browser URL, `Esc` close,
- settings persisted to `~/.config/bloodcheck/settings.json` and loaded on start,
- Windows global hotkeys (`F5` / `F6`) once the host registers them; on Linux the
  same chords work while the HUD is focused until `pkg/ui` lands global hotkeys.

Footprint on the reference Hyprland/NVIDIA host: **3.43 MiB** binary,
**~138 MiB** RSS with the NVIDIA Vulkan ICD selected. Default Vulkan discovery
loads every Mesa ICD (llvmpipe/LLVM) and lands around 230 MiB; set
`VK_ICD_FILENAMES` to the NVIDIA ICD in the launcher if that matters.

The Linux HUD is a transparent, borderless, non-key `SurfaceMode.OverlayHud`
window. It is **not** a `zwlr_layer_shell_v1` surface yet, so the compositor
places it and click-through is not available; Linux global hotkeys and the tray
are tracked in `docs/blood-ui-gaps.md`.

## NixOS / Flake Install

```nix
# In your NixOS flake inputs:
bloodcheck.url = "github:luxus/bloodcheck/v0.3.0";

# In environment.systemPackages or home.packages:
inputs.bloodcheck.packages.${pkgs.system}.default
```

Installs `bloodcheck`, `bloodcheck-chrome-sync`, bundled `data/` (including `ee2_parity.json` and `smart_rules.json`), fonts, Chrome sync extension, `share/applications/bloodcheck.desktop`, and hicolor icons.

## Build

Requirements:

- Blood compiler with `pkg/ui` (a dev build is recommended; `pkg/ui` is vendored
  under `blood/vendor/ui` so no package download is needed),
- Clang 19+ and the development packages for Wayland, XCB (xcb + xcb-randr),
  xkbcommon, FreeType, Fontconfig (and HarfBuzz for text),
- `wgpu-native` v29 headers and library. Point `BLOODCHECK_WGPU_PREFIX` at the
  unpacked release (default `~/.local/wgpu-native`, containing
  `include/webgpu/webgpu.h` and `lib/libwgpu_native.so`).

```sh
just blood-app      # -> blood/target/bloodcheck
just run
./blood/target/bloodcheck --settings   # open a screen directly
./blood/target/bloodcheck --search
./blood/target/bloodcheck --guide
./blood/target/bloodcheck --themes

# no display/GPU required:
wl-paste | ./blood/target/bloodcheck --headless
./blood/target/bloodcheck --json --demo
./blood/target/bloodcheck --headless --item item.txt

# rune-headless-style UI snapshots (offscreen inside pkg/ui, no OS window):
./blood/target/bloodcheck --headless-shot /tmp/settings.png --settings
./blood/target/bloodcheck --headless-shot /tmp/search.png --search --tab 2
./blood/target/bloodcheck --headless-all /tmp/shots   # price/search/settings/guide/themes PNGs
```

`blood/scripts/ui-cc.sh` wraps the host compiler: it expands Blood's response
files, replays `NIX_CFLAGS_COMPILE` on Nix, and locates wgpu-native/XCB. On a
regular Linux distribution with headers in the system paths, `BLOOD_CC=clang`
also works.

Data files (`blood/bloodcheck_app/data/*.json`) are read from
`BLOODCHECK_DATA`, `blood/bloodcheck_app/data`, `bloodcheck_app/data`, or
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
| `blood/bloodcheck_app` | native overlay entry point (`main.blood`) and price-check state |
| `blood/bloodcheck_overlay` | pure overlay logic (`query_builder`, tests) |
| `blood/bloodcheck_trade` | `trade2` client, models, credentials, `poe2scout`, rate limiting |
| `blood/bloodcheck_platform` | settings, hotkeys, geometry, Steam discovery, `Client.txt` tailing |
| `blood/bloodcheck_core` | item parser, stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones |
| `blood/vendor/ui` | vendored `pkg/ui` (retained UI, Wayland/X11/Win32 host, wgpu) |
| `docs/blood-ui-gaps.md` | migration ledger and remaining `pkg/ui` platform gaps |
| `docs/button-logic.md` | every original button/handler mapped to its Blood destination |

## License

MIT. See `LICENSE` (if present) or the repository metadata.
