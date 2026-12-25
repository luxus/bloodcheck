# Blood Rewrite Ledger and `pkg/ui` Platform Gaps

Live status of `vein` in pure Blood (`.blood`). Updated for **`v0.5.0`**
(2026-12-25): signature Vein Bloody obsidian-crimson UI, Arc-style Awakening
onboarding ritual, 10-language PoE 2 support, `pkg/{motion,color,fuzzy,noise}`
adoption, local `vendor/ui` patches, Blood-native guardrails, and module splits.

## Product scope

- **Windows is first-class.** `pkg/ui/win` provides D3D12 + DirectWrite + Win32/DComp +
  UIA with zero external DLLs. `vein` ships Win32 C shims (`win_native.c`,
  `win_hotkeys.c` with consuming `WH_KEYBOARD_LL`) and Blood wrappers for private
  atomic writes, Named Pipe IPC, `SendInput`, `ShellExecuteW`, cursor/PoE 2
  foreground detection, HKCU Native Messaging registration, and panel origin control.
- **Linux/Hyprland uses native `zwlr_layer_shell_v1`.** `FloatingPanel` popups open via
  `ui.Window.open_layer` (`WaylandLayer.Overlay`, `exclusive_zone: -1`, `keyboard: .OnDemand`)
  with Hyprland cursor-anchored margins, daemon hide/show (`--daemon`), and a custom
  `StatusNotifierItem` tray implemented in `blood/vein_platform/linux_tray.c` + `tray.blood`
  (wired directly in `main.blood`).
- **Right click and horizontal scroll are not requirements.** The overlay uses left click,
  vertical scroll, and keyboard.

## Pins and toolchain

- Blood packages are pinned to **`v0.0.22`** (`0d07ddcf89721ce27cff19f8a346029fc0f28937`)
  in `blood/*/package.blood` and locked in `blood/package.lock` (17 verified deps,
  including `fuzzy`, `motion`, `color`, and `noise`).
- `blood/vendor/ui` and `blood/vendor/abi` are synced from `v0.0.22` (upstream
  `compiler/check/provide/policy.blood` still disallows `Cap.Unsafe` for external
  `.blood/pkgs/*` dependencies, so local vendoring remains required).
- `blood/cc.sh` expands Blood's `@response-file` link invocations for wrapped compilers.
- `blood/scripts/ui-cc.sh` builds the native Linux `pkg/ui` host against Clang,
  `wgpu-native` **`v29.0.1.1`**, and Wayland/XCB/xkbcommon/FreeType/Fontconfig/HarfBuzz.

## Local `vendor/ui` patches (from upstream `anomalyco/blood` after `0d07ddcf`)

- **Applied `033f14b0`** (`gpu/abi.blood`, `gpu/encode.blood`, `inspect/layout_lint.blood`,
  `slab/layout.blood`): keep tall single-line text fields vertically centered and
  unwrapped via `single_line_field_text_band` (using `zoom = 1.0, zoom_y = 1.0` since
  per-node presentation scaling is absent at `0d07ddcf`).
- **Applied `100ed29d`** (`win/ui_win.h`, `win/shell_win.c`): Windows Alt chords,
  scancodes, `EV_TEXT` base key, and key-up events.
- **Evaluated & N/A at `0d07ddcf`**:
  - `a0b239fd` (raw `Font` field stamping): all 5 `ui.Font` fields at `0d07ddcf` are
    already hashed in `slab/rev.blood`.
  - `756b12d5` (`ui.canvas.scaled` trim window): `scaled()` does not exist at `0d07ddcf`.
  - `2082d05e` (clip overflowing text runs): touches only `pkg/ui/web/js/render.js`
    (browser/WASM backend, unused by Vein).

## Progress (`v0.5.0`)

| Area | Blood target | Status | Notes |
|---|---|---|---|
| `vein_core` | `blood/vein_core` | `done` | Parser + 10-language `locale.blood` / `locale_strings.blood` (`en`, `de`, `fr`, `es`, `pt`, `ru`, `ja`, `ko`, `th`, `cmn-Hant`), `item_db.blood`, `smart_rules.blood`, `loot_filter.blood`, `pkg/verify` proofs |
| `vein_trade` | `blood/vein_trade` | `done` (mock-http tests pending) | models + localized trade URL helpers, error, http, client, credentials, `poe2scout`, economy, icons, updater |
| `vein_platform` | `blood/vein_platform` | `done` (Linux + Windows) | Linux (`linux_native.c`, `linux_tray.c` SNI tray) + Windows (`win_native.c`, `win_hotkeys.c` `WH_KEYBOARD_LL`), `game_language` setting |
| `vein_overlay` | `blood/vein_overlay` | `done` | `pkg/fuzzy` Smith-Waterman item search ranking, `ModFilterBuildOptions` / `NumericFieldOptions`, query builder, demo fixtures |
| `vein_app` | `blood/vein_app` | `done` | Signature Vein Bloody obsidian-crimson UI (47-theme selector paused), Arc-style `Awakening` ritual & 3-step onboarding (`onboarding_state.blood`), `pkg/motion` + `pkg/noise` organic `quad_bezier` arterial FX, `pkg/color` WCAG contrast audit, 10-language Settings & onboarding pickers, split `app_loop_ops.blood` & `model_settings.blood` |
| `vein_tool` | `blood/vein_tool` | `done` | Blood-native `guards.blood` (package boundaries, single rev pin, view/FX event-loop guard, file/folder limits, private strings, lockfile check) and `dep_budget.blood` (`blood/package.lock`), `sync_stats.blood` compact locale generator |
| `vein_chrome_sync` | `blood/vein_chrome_sync` | `done` (Linux + Windows) | Unix socket on Linux, Named Pipe `\\.\pipe\vein_ipc` on Windows |

## Accepted Linux limitations (waived)

1. **Per-rect click-through (`blood_ui_set_overlay_hits`)** is a no-op on Linux; full-surface `ignores_mouse` is supported.
2. **Right click / horizontal scroll** are absent on Wayland (not required by product scope).
3. **X11 cursor shapes** return `0`; Wayland is implemented.
4. **Glass/frost and built-in icon atlas** are absent on Linux; app renders vector icons via `v.canvas_static` and RGBA textures via `sh.upload_image`.
5. **A11y/IME**: IME is Wayland-only; AT-SPI2 is compiled off.

## Remaining genuine gaps

1. **Upstream `pkg/ui/desktop` system tray**: `desktop_stub.c` remains absent upstream; Vein uses its own working Linux SNI tray (`vein_platform/linux_tray.c` + `tray.blood`) and Win32 tray directly.
2. **Live Windows runtime check**: CI compiles against Win32/D3D12, but runtime behavior (`WH_KEYBOARD_LL`, `SendInput`, Named Pipe IPC, DPI scaling, Chrome HKCU sync) still warrants interactive desktop verification.
3. **Mock HTTP tests**: add fake `http.Client` integration tests for `vein_trade`.
4. **Un-vendoring `vendor/ui`**: blocked upstream by external-dep `Cap.Unsafe` policy in `compiler/check/provide/policy.blood`.
