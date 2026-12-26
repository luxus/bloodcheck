# Blood Rewrite Ledger and `pkg/ui` Platform Gaps

Live status of `vein` in pure Blood (`.blood`). Updated for **`v0.7.1`** +
Blood **`v0.0.23`** (`f3fc22cb`) + `grisetio/blood-nix` (2026-12-25): signature
Vein Bloody obsidian-crimson UI, transparent click-through startup splash HUD,
Arc-style Awakening onboarding ritual, 10-language PoE 2 support,
`pkg/{motion,color,fuzzy,noise,html}` adoption, local `vendor/ui` patches,
Blood-native guardrails, and the `vein.luxus.ai` Blood-WASM showcase site.

## Product scope

- **Windows is first-class.** `pkg/ui/win` provides D3D12 + DirectWrite + Win32/DComp +
  UIA with zero external DLLs. `vein` ships Win32 C shims (`win_native.c`,
  `win_hotkeys.c` with consuming `WH_KEYBOARD_LL`) and Blood wrappers for private
  atomic writes, Named Pipe IPC, `SendInput`, `ShellExecuteW`, cursor/PoE 2
  foreground detection, HKCU Native Messaging registration, and panel origin control.
- **Linux/Hyprland uses native `zwlr_layer_shell_v1`.** `FloatingPanel` popups open via
  `ui.Window.open_layer` (`WaylandLayer.Overlay`, `exclusive_zone: -1`, `keyboard: .OnDemand`)
  with Hyprland cursor-anchored margins, daemon hide/show (`--daemon`), a click-through
  `300×340` transparent startup splash HUD (`OverlayHud`), and a custom
  `StatusNotifierItem` tray implemented in `blood/vein_platform/linux_tray.c` + `tray.blood`
  (wired directly in `main.blood`).
- **Right click is opt-in; horizontal scroll is not a requirement.** The overlay uses
  left click, vertical scroll, and keyboard/controller cycling as primary input;
  right-click mod exclusion is exposed opt-in via `right_click_exclude_mod` (default `false`).

## Pins and toolchain

- Blood packages are pinned to official **`v0.0.23`** (`f3fc22cb0beab5bef698feaf274a7d472deb61af`)
  in `blood/*/package.blood` and locked in `blood/package.lock` (18 verified deps,
  including `fuzzy`, `motion`, `color`, `noise`, and `html`).
- Nix builds and dev shells use [`github:grisetio/blood-nix`](https://github.com/grisetio/blood-nix)
  (`blood` `0.0.23` + `blood-ui` with `wgpu-native` **`v29.0.1.1`**). `blood-ui` splits
  outputs into `${blood-ui}/lib` and `${blood-ui.dev}/include` and must stay in
  `buildInputs` (never `nativeBuildInputs` or devShell `packages`).
- `blood/vendor/ui` and `blood/vendor/abi` are synced directly from `f3fc22cb`
  (upstream `compiler/check/provide/policy.blood:52` still disallows `Cap.Unsafe` for external
  `.blood/pkgs/*` dependencies, so local vendoring remains required).
- `blood/cc.sh` expands Blood's `@response-file` link invocations for wrapped compilers.
- `blood/scripts/ui-cc.sh` builds the native Linux `pkg/ui` host against Clang,
  `wgpu-native` **`v29.0.1.1`** (via `VEIN_WGPU_INCLUDE`/`VEIN_WGPU_LIB` from `blood-ui`
  or `VEIN_WGPU_PREFIX` fallback), and Wayland/XCB/xkbcommon/FreeType/Fontconfig/HarfBuzz.
- `site/wasm/build.sh` compiles the zero-import Blood-WASM engine (`site/public/vein-web.wasm`,
  129 KB) using unwrapped Clang (`BLOOD_CC`) inside `nix develop path:.`.

### Upstream Blood Sync Checkpoint

| Date | Commit (`anomalyco/blood`) | Notes |
|---|---|---|
| 2026-12-24 | `0d07ddcf89721ce27cff19f8a346029fc0f28937` (`v0.0.22`) | Initial `v0.5.0` pin + manual local patches `033f14b0`, `100ed29d` |
| 2026-12-25 | `08618a7c632b406c9baa69cd545212b9c7b51a90` (`dev`, `2026-12-24 18:33:48 -0800`, `#4428`) | Full sync of 18 locked deps + `vendor/ui` + `vendor/abi` + `flake.nix`; verified on `blood 0.0.22 (#63304391, store vintage #ce5d0f30)` |
| 2026-12-25 | `f3fc22cb0beab5bef698feaf274a7d472deb61af` (`v0.0.23`) | Upgraded to official `v0.0.23`, switched `flake.nix` to `grisetio/blood-nix` (`blood` + `blood-ui`), synced `vendor/ui` + `vendor/abi` + CI/Release workflows, added focus-owned `View.on_key` for `#4975` |
| 2026-12-26 | `c4ef158a0` (`dev`, read-only audit checkpoint) | Audited ahead of upcoming `v0.0.24` upgrade (note `e03d95cc5` `ui.motion` → `motion` and `1cf058c12` `gpu` dep); cherry-picked 4 `pkg/ui` commits (`5e1ab940b`, `a70fa8c62`, `a6cfff92a`, `a79a023c6`) into `vendor/ui` in Wave 1 (`a2669de` / `2147241`) |

To inspect everything new in upstream `anomalyco/blood` since the last sync:

```bash
git -C ../blood fetch origin dev && git -C ../blood log --oneline f3fc22cb0beab5bef698feaf274a7d472deb61af..origin/dev -- pkg/ui pkg/abi pkg/http pkg/tls pkg/image pkg/motion pkg/color pkg/fuzzy pkg/noise pkg/verify pkg/toml pkg/regex pkg/svg pkg/audio pkg/timeline std/
```

## Local `vendor/ui` patches

- **`blood/vendor/ui/linux/wgpu_linux.c`**: explicitly pass `WGPUInstanceExtras`
  (`Vulkan | GL` backends) and wire `wgpuSetLogCallback` / `BLOODCHECK_WGPU_LOG`
  (default `Off`) for NixOS/wgpu-native v29 compatibility.
- **`blood/vendor/ui/linux/text_linux.c` & `wgpu_linux.c`**: replace the single
  static fallback face (`DejaVu Sans` / `Noto Sans`) with a 16-slot dynamic
  Fontconfig fallback chain (`FC_CHARSET` + `FC_COLOR = FcFalse`) so CJK, Thai,
  and rare symbols render and measure accurately without `NOGLYPH` boxes.
- **`blood/vendor/ui/web/surface.blood:198-201`**: local `Surface.invalidate`
  helper marking `s.win.pending` for a full `draw` rebuild on the next `step`
  (called 6× by `blood/vein_web_ui/web_ui.blood`).
- All prior `033f14b0` / `100ed29d` patches are included directly via the `v0.0.23` (`f3fc22cb`) sync.

### Cherry-picked upstream `v0.0.24` `pkg/ui` commits (Wave 1, `a2669de` / `2147241`)

- **`5e1ab940b` (`#299`)**: right/middle-click delivery via `HostEvent.mods`
  (`UI_BUTTON_LEFT`/`UI_BUTTON_RIGHT`/`UI_BUTTON_MIDDLE`, `UI_BUTTON_SHIFT`,
  `UI_BUTTON_MASK`) across `ui_host_abi.h`, `shell_linux.{h,c}`,
  `wayland_linux.c`, `x11_linux.c`, and `win/shell_win.c` (with left-only guard
  in `field/host.blood`). Vein exposes opt-in `right_click_exclude_mod`
  (default `false` so left-click/controller cycling remains primary).
- **`a70fa8c62` (`#6069`)**: Wayland clipboard polling past 50 ms slices via
  `wl_clip_poll_fd` / `wl_clip_read_fd` / `wl_clip_flush_receive` with monotonic
  deadline and `EINTR` retry (`wayland_linux.c`).
- **`a6cfff92a` (`#4250`)**: `wgpuInstanceEnumerateAdapters` guard in
  `wgpu_linux.c:803` before `wgpuInstanceCreateSurface` (preserving
  `WGPUInstanceBackend_Vulkan | WGPUInstanceBackend_GL` fallback).
- **`a79a023c6` (`#5612`)**: dynamic image instance buffer growth past
  `INITIAL_IMAGE_INSTS` (`1024`) in `wgpu_linux.c` and `win/d3d12_win.c`.

## Progress (`v0.7.0`)

| Area | Target | Status | Notes |
|---|---|---|---|
| `vein_core` | `blood/vein_core` | `done` | Parser + 10-language `locale.blood` / `locale_strings.blood` (`en`, `de`, `fr`, `es`, `pt`, `ru`, `ja`, `ko`, `th`, `cmn-Hant`), Magic Breach Tablet base-type safeguards + `items.ndjson` audits, `smart_rules.blood`, `loot_filter.blood`, `pkg/verify` proofs |
| `vein_trade` | `blood/vein_trade` | `done` (mock-http tests pending) | models + localized trade URL helpers, HTTP 400 `item_type` retry, error, http, client, credentials, `poe2scout`, economy, 14 startup core currency icons, updater |
| `vein_platform` | `blood/vein_platform` | `done` (Linux + Windows) | Linux (`linux_native.c`, `linux_tray.c` SNI tray, detached URL opener) + Windows (`win_native.c`, `win_hotkeys.c` `WH_KEYBOARD_LL`), `game_language` setting |
| `vein_overlay` | `blood/vein_overlay` | `done` | `pkg/fuzzy` Smith-Waterman item search ranking, `ModFilterBuildOptions` / `NumericFieldOptions`, Magic+Pseudo rarity eligibility, query builder, demo fixtures |
| `vein_app` | `blood/vein_app` | `done` | Signature Vein Bloody obsidian-crimson UI, `300×340` transparent click-through startup splash HUD (`brand:vein_glow`), Arc-style `Awakening` ritual & 3-step onboarding, `pkg/motion` + `pkg/noise` organic FX, hover-only button drips, focus-owned Search `Left`/`Right` bindings (`#4975`), 10-language pickers |
| `vein_tool` | `blood/vein_tool` | `done` | Blood-native `guards.blood` (package boundaries, single rev pin, view/FX event-loop guard, file/folder limits, private strings, lockfile check), `dep_budget.blood`, `sync_stats.blood` |
| `vein_chrome_sync` | `blood/vein_chrome_sync` | `done` (Linux + Windows) | Auto-registered `io.vein.sync` native messaging host; Unix socket on Linux, Named Pipe `\\.\pipe\vein_ipc` on Windows |
| `vein_web` / `site` | `site/` (`vein.luxus.ai`) | `done` | Pure Blood-WASM FX & PoE 2 parser engine (`vein-web.wasm`, 129 KB, 0 host imports) + Cloudflare Workers (`cf` + `cloudflare.config.ts`) interactive showcase |

## Improved / Working at `v0.0.23` (`f3fc22cb`)

1. **Wayland layer-shell overlay** (`zwlr_layer_shell_v1`) — full-canvas overlay with cursor-anchored placement and keyboard exclusivity works on Hyprland.
2. **Wayland & X11 cursor shapes + rotated display size** — `wp_cursor_shape_device_v1` works natively on Wayland; X11 cursor shapes are now implemented (`#4745`, `shell_linux.c:2097` → `x11_set_cursor` in `x11_linux.c:1740`) using core X11 cursor font glyphs, alongside Wayland rotated display size fixes.
3. **Wayland IME** — active and routed through `EV_PREEDIT` / `EV_COMMIT`.
4. **Symbol / file / emoji icons & shaped glyphs on Linux** — `linux_lower_icons` works without a BGRA8 atlas; glyph atlas allows up to 2048px (`#4627`) and shaped-glyph scratch buffer grows past 4096 (`#4603`).
5. **Single-line text fields, focused-key priority & Linux scroll** — upstream `033f14b0` (vertical centering), `100ed29d` (Windows Alt chords), `#4975` (focused text-field keys ahead of `View.key` shortcuts), and `#4477` (pointer position before scrolling on Linux) are all synced via `v0.0.23`.
   - *Vein note for `#4975`:* Because focused text fields now claim `Left`/`Right` ahead of window-level `View.key`, `item_search_input` in `blood/vein_app/view_item_search.blood` attaches focus-owned `v.on_key(...)` bindings for empty-query `Left`/`Right` and `Alt+Left`/`Alt+Right`.
6. **`grisetio/blood-nix` hermetic Nix builds** — `nix build path:.#default` and `nix develop` now consume `blood` (`v0.0.23`) and `blood-ui` (`wgpu-native 29.0.1.1`) directly without manual toolchain/wgpu derivations.
7. **Right/middle-click delivery across Wayland, X11, and Win32** (`5e1ab940b`, `#299`) — cherry-picked into `vendor/ui` in Wave 1 (`a2669de` / `2147241`); `UI_BUTTON_RIGHT` / `UI_BUTTON_MIDDLE` are delivered in `HostEvent.mods` (`wayland_linux.c:694-695`, `x11_linux.c:1277-1278`, `win/shell_win.c:1448,1473`). Vein keeps `right_click_exclude_mod` opt-in (default `false`).
8. **Wayland clipboard polling, wgpu adapter guard, and dynamic image buffers** — `a70fa8c62` (`#6069`), `a6cfff92a` (`#4250`), and `a79a023c6` (`#5612`) cherry-picked into `vendor/ui` in Wave 1 (`a2669de` / `2147241`).

## Planned / Later Improvements (Linux & `pkg/ui`)

1. **Wayland horizontal scroll** (`wayland_linux.c:716`) — still vertical axis (`WL_POINTER_AXIS_VERTICAL_SCROLL`) only at `v0.0.23`.
2. **Per-rect click-through (`blood_ui_set_overlay_hits`)** (`shell_linux.c:2102, 2579`) — still a no-op returning `1uLL`; full-surface `ignores_mouse` works. Useful later for non-modal passthrough HUD widgets.
3. **Full-color BGRA8 icon atlas (`UI_CAP_ICONS`) & blur/frost (`QUAD_FROST`)** — `UI_CAP_GLASS` / `QUAD_FROST` remain macOS-only and `UI_CAP_ICONS` stays unset (`shell_linux.c:1257`). Vein uses `sh.upload_image` for crisp PoE 2 item icons and procedural obsidian-crimson glow in the meantime.
4. **AT-SPI2 accessibility (`UI_CAP_A11Y`)** — still gated off at `shell_linux.c:1893-1895` (`UI_LINUX_A11Y_ENABLED == 0`) pending a full `org.a11y.Bus` adapter with object registration and `siiva{sv}` signals.

## Upstream Blockers & Verification Backlog

1. **Upstream `pkg/ui/desktop` on Linux**: `pkg/ui/desktop/desktop_stub.c` still returns `BLOOD_DESKTOP_ERR_UNSUPPORTED` on Linux and Windows at `v0.0.23` (no upstream Linux tray or notifications yet). Vein keeps its working Linux SNI tray (`vein_platform/linux_tray.c` + `tray.blood`), detached `xdg-open` launcher (`vein_platform_linux_open_url`), and Win32 tray/opener.
2. **Un-vendoring `vendor/ui`**: still blocked upstream by external-dep `Cap.Unsafe` policy in `compiler/check/provide/policy.blood:52` at `v0.0.23`.
3. **Live Windows runtime check**: CI compiles against Win32/D3D12, but runtime behavior (`WH_KEYBOARD_LL`, `SendInput`, Named Pipe IPC, DPI scaling, Chrome HKCU sync) still warrants interactive desktop verification.
4. **Mock HTTP tests**: add fake `http.Client` integration tests for `vein_trade`.
5. **Blood `v0.0.23` cache housekeeping**: upstream moved default workspace stores from `<repo>/.blood/` to `<cache>/v1/ws/<key>/f36/` (`v1/pkgs/` for locked deps); CI/tooling should avoid assuming `.blood/` is the active cache directory.
