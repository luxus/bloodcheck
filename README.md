# Vein

**Vein — PoE 2 Price Checker written in Blood.**

Native Path of Exile 2 price checker for **Linux** (Wayland / Hyprland) and
**Windows**, written in [Blood](https://github.com/anomalyco/blood) with the
`pkg/ui` retained-mode toolkit. No Electron, no WebView, no .NET, no automated
trading.

`vein` reads a PoE 2 item from the clipboard, parses it, builds a
conservative `trade2` query, fetches listings, and shows a compact overlay HUD
with the price distribution and the cheapest sellers.

## Status

Vein is a native overlay HUD with:

- clipboard price check on start (`Ctrl+C` the item in game, then open the overlay),
- `search` + `fetch` against the official `trade2` API, with Cloudflare/401/429
  detection and the GGG rate-limit policy,
- a five-screen `pkg/ui` shell: **Price** (header/chips, defence row, Smart Preselect v2 modifier/pseudo rows with tier/min, price range, hideout requests, listings, URL),
  **Search** (name/base lookup with results), **Settings** (General, Shortcuts,
  Chat, Regex, Account), **Guide**, and **Themes**,
- `F5` refresh from the clipboard, `F6` copy the browser URL, `Esc` close,
- settings persisted to `~/.config/vein/settings.json` and loaded on start,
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
vein.url = "github:luxus/vein/v0.4.1";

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

- Blood compiler with `pkg/ui` (a dev build is recommended; `pkg/ui` is vendored
  under `blood/vendor/ui` so no package download is needed),
- Clang 19+ and the development packages for Wayland, XCB (xcb + xcb-randr),
  xkbcommon, FreeType, Fontconfig (and HarfBuzz for text),
- `wgpu-native` v29 headers and library. Point `VEIN_WGPU_PREFIX` at the
  unpacked release (default `~/.local/wgpu-native`, containing
  `include/webgpu/webgpu.h` and `lib/libwgpu_native.so`).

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
files, replays `NIX_CFLAGS_COMPILE` on Nix, and locates wgpu-native/XCB. On a
regular Linux distribution with headers in the system paths, `BLOOD_CC=clang`
also works.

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
| `docs/blood-ui-gaps.md` | migration ledger and remaining `pkg/ui` platform gaps |
| `docs/button-logic.md` | every original button/handler mapped to its Blood destination |

## License

MIT. See `LICENSE` (if present) or the repository metadata.
