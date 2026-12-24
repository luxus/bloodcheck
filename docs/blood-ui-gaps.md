# Blood Rewrite Ledger and `pkg/ui` Platform Gaps

Live status of moving `bloodcheck` to pure Blood (`.blood`). Re-audited and updated
after upgrading to Blood **`v0.0.22` (`0d07ddcf`)**, adopting Linux `wlr-layer-shell` +
`Window.watch_fd` + daemon hide/show, adding native Windows Win32 C shims, and adding
GitHub Actions Linux + Windows CI (2026-12-24).

## Product scope

- **Windows is first-class.** `pkg/ui/win` provides D3D12 + DirectWrite + Win32/DComp +
  UIA with zero external DLLs. `bloodcheck` now ships Win32 C shims and Blood wrappers
  for private atomic writes, Named Pipe IPC, `SendInput`, `ShellExecuteW`, cursor/PoE 2
  foreground detection, HKCU Native Messaging registration, `Window.register_hotkey`,
  and `Window.set_panel_origin`.
- **Linux/Hyprland uses native `zwlr_layer_shell_v1`.** `FloatingPanel` popups open via
  `ui.Window.open_layer` (`WaylandLayer.Overlay`, `exclusive_zone: -1`, `keyboard: .OnDemand`)
  with Hyprland cursor-anchored `top`/`left` margins and clean hide/show daemon mode (`--daemon`).
- **Right click and horizontal scroll are not requirements.** The overlay uses left click,
  vertical scroll, and keyboard.

## Pins and toolchain

- Blood packages are pinned to **`v0.0.22`** (`0d07ddcf89721ce27cff19f8a346029fc0f28937`)
  in `blood/*/package.blood` and locked in `blood/package.lock`.
- `blood/vendor/ui` and `blood/vendor/abi` are synced from `v0.0.22` (upstream
  `compiler/check/provide/policy.blood` still disallows `Cap.Unsafe` for external
  `.blood/pkgs/*` dependencies, so local vendoring remains required).
- `blood/cc.sh` expands Blood's `@response-file` link invocations for wrapped compilers.
- `blood/scripts/ui-cc.sh` builds the native Linux `pkg/ui` host against Clang,
  `wgpu-native` **`v29.0.1.1`**, and Wayland/XCB/xkbcommon/FreeType/Fontconfig/HarfBuzz
  (run inside `direnv exec .` or `devenv shell`).
- CI workflow: `.github/workflows/ci.yml` builds and smoke-tests both `ubuntu-latest`
  and `windows-2025` (official `blood-0.0.22-windows-x86_64.zip`). Actions are
  SHA-pinned (`actions/checkout@v7.0.1`, `actions/upload-artifact@v7.0.2`); Windows
  configures MSVC/Win11 SDK via `Enter-VsDevShell` and provisions LLVM `21.1.8`, and
  both Linux and Windows artifacts bundle `blood/bloodcheck_app/assets/fonts/*.ttf`.

## Progress

| Area | Blood target | Status | Notes |
|---|---|---|---|
| `bloodcheck_core` | `blood/bloodcheck_core` | `done` | Parser (`parse_item_with_db`), Layer 1 `item_db.blood` (`items.ndjson` + `lower_better_stats.json`), Layer 2 `smart_rules.blood` (`smart_rules.json`), Layer 3 `loot_filter.blood` (NeverSink `.filter` booster), stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones, `pkg/verify` proofs |
| `bloodcheck_trade` | `blood/bloodcheck_trade` | `done` (mock-http tests pending) | models, error, http, client, credentials (`parse_curl_credentials`), `poe2scout`, `economy`, `icons`, `updater` (SHA-256), Linux + Win32 `fs_private.c` |
| `bloodcheck_platform` | `blood/bloodcheck_platform` | `done` (Linux + Windows) | Linux: IPC, Hyprland, evdev, uinput, clipboard, `/proc` Gamescope walker (`linux_native.c`). Windows: `win_native.c` + `windows_platform.blood` (atomic fs, cursor, foreground, `SendInput`, `ShellExecuteW`, exe path, HKCU registry, Named Pipe IPC) |
| `bloodcheck_overlay` | `blood/bloodcheck_overlay` | `done` | filter state, 47 OpenCode themes, query builder, item search, demo fixtures, unit tests |
| `bloodcheck_app` | `blood/bloodcheck_app` | `done` | Headline-integrated 3-icon switcher (`Scale` / `Search` / `Settings` — no separate topbar), `Inter v4.1` bundled TTFs (no `FACE_TABULAR_MONO`), `Detent × Strata` calm two-tray layout, inline Unique economy beside title, `typical` lower-cluster headline price, gold-to-neutral tier ladder (`T1`–`T4+`), dimmed compact empty bound inputs, clickable footer league (2-step confirm) & `Esc` keycap, inline Color theme dropdown inside `Settings → Appearance`, `Setup Guide` at bottom of `General`, tactile `bargain_poe2`-style `shortcut_recorder` across Shortcuts/Chat/Regex (with editable `ChatCommand.description`), Chrome Sync primary + collapsible `Manual Session` fallback, real cached PoE 2 CDN icons (`seed_cached_icons`), transient `"Saved"` toast, keyboard/future-controller `Nav*` navigation (guarded by `field_has_keys`), background worker/watcher, `open_layer` cursor anchoring, `--daemon` hide/show, `Window.watch_fd`, Windows `register_hotkey` + `set_panel_origin`, CLI subcommands, headless `--preview` |
| `bloodcheck_chrome_sync` | `blood/bloodcheck_chrome_sync` | `done` (Linux + Windows) | Unix socket on Linux, Named Pipe `\\.\pipe\bloodcheck_ipc` on Windows |
| `bloodcheck_tool`, `promo_video` | same | `done` | `sync_stats.blood` updated to `blood/bloodcheck_app/data` |
| CI | `.github/workflows/ci.yml` | `done` | `ubuntu-latest` (check/lint/test/guards/build/headless preview) + `windows-2025` (check/test/D3D12 build/CLI smoke); SHA-pinned `checkout@v7.0.1` + `upload-artifact@v7.0.2`, `Enter-VsDevShell`, LLVM `21.1.8`, bundled fonts in artifacts |

## Visual design & navigation (2026-12-24)

1. **Bundled `Inter v4.1` typography** (`blood/bloodcheck_app/assets/fonts/`, `fonts.blood`):
   static TTF weights loaded into `ui.FACE_USER` slots 16–22 on Linux/Windows (`Segoe UI` /
   `sans-serif` fallback); `font_ui` maps standard `ui.FACE_*` constants through `ui_face`
   so macOS keeps native SF Pro. `font_tabular` uses Inter Medium (never `FACE_TABULAR_MONO`;
   monospace is reserved for code snippets, commands, and regex patterns).
2. **`Detent × Strata` calm two-tray surface system** (`palette.blood`, `widgets.blood`, `graphics.blood`):
   opaque linear-light-safe tonal tiers, concentric radii, detent spring transitions
   (`duration: 0.12, bounce: 0.0`), crisp `Scale` trade icon, 3-swatch `Palette` icon, no
   nested card-in-card borders, and no vertical edge bars.
3. **Clickable vs. passive affordances**: interactive buttons/toggles render as raised `Key`s
   with edge border, contact shadow, hover/press states, and `focus_for`; secondary listing
   filters use understated `quiet_toggle`; passive labels (`Q+20%`, `PSDO`/`PRE`/`SUF`,
   `T2+`, `×2`, `6/42`) render typographically; `T1` uses warm PoE gold → `T2` silver →
   `T3` slate → `T4+` faint; empty `min`/`max` bound inputs shrink and blend into background.
4. **Wide 2-tray Price Check overlay** (`view_popup_header.blood`, `view_popup.blood`, `headless.blood`, `main.blood`):
   pure currency stays compact (`520×275`); all other items split into left unified filters +
   modifiers tray and right `364pt` listings tray (`920×560`, uniques `940×580`).
   Unique market price + sparkline sit inline beside the item name in the header.
   Right-pane headline uses **`typical`** (lower-cluster price skipping single lowball outliers,
   `compute_typical_price`) alongside quiet `floor · med · max`. Footer has 2-step clickable
   league (`"Press again to change"`) and clickable `Esc` keycap button.
5. **Headline-integrated 3-icon switcher & streamlined Settings** (`view_shell.blood`, `view_settings.blood`, `view_settings_tabs.blood`):
   the separate topbar is removed; the recessed `[ Scale | Search | Settings ]` switcher sits
   on the right of every screen's headline. Static `"Auto-saved"` is replaced by a transient
   floating toast (`toast_until_ms`). Sidebar drops uppercase category headers and moves
   `Setup Guide` to the bottom of `General`. `Appearance` hosts `Color theme` as a single row
   with an inline searchable dropdown. `Shortcuts`, `Chat Commands` (with editable
   `description`, no reference table), and `Regex Hotkeys` use tactile `shortcut_recorder`
   keycaps. `PoE 2 Account` prioritizes Chrome Sync (compact single row when connected) and
   collapses `Manual Session` by default once connected. Onboarding step badges show green
   checkmarks only when complete and neutral well numbers otherwise.
6. **Real cached PoE 2 icons & keyboard/controller navigation** (`graphics.blood`, `model.blood`, `view_shell.blood`, `main.blood`):
   `seed_cached_icons` decodes cached `poe.ninja` / `web.poecdn.com` PNG/WebP art in both live
   runs and headless previews. `Nav*` bindings (`Up`/`Down`/`Left`/`Right`/`Enter`/`PageUp`/`PageDown`,
   `F1`/`F2`/`F3`/`F5`/`F6`/`Escape`) are guarded by `field_has_keys` and disabled while
   recording a shortcut.
7. **Collapsible & repositionable trade results pane** (`view_popup.blood`, `main.blood`, `settings.blood`, `view_settings.blood`):
   the results pane collapses completely while `SearchOutcome.ManualReady` (compact `560×560`
   popup before search) and expands automatically on search in the configured position
   (`results_position`: `left` / `right` / `bottom`) with live `Window.set_logical_size` updates.
8. **3-layer data-driven intelligence** (`item_db.blood`, `smart_rules.blood`, `loot_filter.blood`, `sync_stats.blood`):
   - **Layer 1 (EE2 compact NDJSON + Sidekick-style live sync)**: `blood/bloodcheck_app/data/items.ndjson`
     (4,560 items, zero-copy `std.json.Cursor` O(1) lookup for categories, unique base recovery, and
     icon URLs) + `lower_better_stats.json` (20 `better: -1` suffixes). Regenerated via
     `bloodcheck-tool sync-stats` (network or `--local-ee2 DIR`).
   - **Layer 2 (`smart_rules.json`)**: declarative versioned scoring + pseudo-stat rule definitions
     shipped in `blood/bloodcheck_app/data/smart_rules.json` with optional user override at
     `$XDG_CONFIG_HOME/bloodcheck/smart_rules.json` and identical compiled defaults.
   - **Layer 3 (NeverSink `.filter` booster)**: parses PoE 2 FilterBlade `.filter` files off the UI
     thread (ignoring `Hide`, `Continue` decorators, and vowel-count rules) to boost valuable
     crafting/exotic `BaseType`s + `ItemLevel` thresholds and `HasExplicitMod` chase affixes, with
     `NS · <tier>` and `Chase` badges and auto-detection in `Settings → General`.

## Resolved upstream gaps (since `28cf1fb0` → `v0.0.22`)

1. **`zwlr_layer_shell_v1` (`#224`)**: popup uses `ui.Window.open_layer` with `WaylandLayer.Overlay`, `exclusive_zone: -1`, and Hyprland cursor-anchored `top`/`left` margins.
2. **Linux FD watch (`#1050`)**: `TriggerServer` and `EvdevHotkeyListener` descriptors register directly via `Window.watch_fd` with `FdWake.rearm` and adaptive poll timeouts (`16 ms` active / `100 ms` idle).
3. **Wayland Hide/Show (`#2579`)**: `--daemon` mode starts hidden and toggles cleanly via `sh.set_visible(...)` without hanging `present`.
4. **Linux renderer/text fixes (`#1723`, `#2593`, `#2915`, `#3199`, `#2847`)**: dynamic stroke/quad/tri buffers, large-image/full-atlas/device-lost handling, deterministic text-width caching.
5. **Windows compiler archives (`#1504`, `#671`)**: official `blood-0.0.22-windows-x86_64.zip` enables native Windows CI builds.

## Accepted Linux limitations (waived)

1. **Per-rect click-through (`blood_ui_set_overlay_hits`)** is still a no-op on Linux; full-surface `ignores_mouse` is supported.
2. **Right click / horizontal scroll** are absent on Wayland (not required by product scope).
3. **X11 cursor shapes** return `0`; Wayland is implemented.
4. **Glass/frost and built-in icon atlas** are absent on Linux; app renders vector icons via `v.canvas_static` and RGBA textures via `sh.upload_image`.
5. **A11y/IME**: IME is Wayland-only; AT-SPI2 is compiled off.

## Remaining genuine gaps

1. **System tray**: `pkg/ui/desktop` still links `desktop_stub.c` on Linux (`StatusNotifierItem` absent) and does not yet expose `TrayHost` on Windows.
2. **Live Windows runtime check**: the Windows build compiles via CI against Win32/D3D12, but runtime behavior (`SendInput`, `RegisterHotKey`, Named Pipe IPC, DPI scaling, Chrome HKCU sync) still needs a real Windows desktop smoke check.
3. **Mock HTTP tests**: add fake `http.Client` integration tests for `bloodcheck_trade`.
4. **Un-vendoring `vendor/ui`**: blocked upstream by external-dep `Cap.Unsafe` policy in `compiler/check/provide/policy.blood`.
5. **Minor lint advice** (non-fatal): `Palette` `large_copy_struct`, `ModFilterRow.from_parsed` and `NumericFilterField.new_numeric` `bool_param_flag`.
