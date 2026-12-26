# Blood Rewrite Ledger and `pkg/ui` Platform Gaps

Live status of `vein` in pure Blood (`.blood`). Updated for **`v0.8.1`** +
Blood **`v0.0.23`** (`f3fc22cb`) + `grisetio/blood-nix` **`40f6e6e`**
(2026-12-26): signature Vein Bloody obsidian-crimson UI, transparent
click-through startup splash HUD, Awakening ritual + 4-step onboarding wizard,
Telemetry & Whisper Mini-HUD, Wealth tracker, Linux evdev / Windows XInput
gamepad support, Sidekick-style shortcuts, 10-language PoE 2 support,
`pkg/{motion,color,fuzzy,noise,html}` adoption, Wave 1 + Wave 2 `vendor/ui`
backports, strict zero-allow lint & `@budget` suites, mock-HTTP tests,
Blood-native guardrails, and the `vein.luxus.ai` dual-WASM showcase site.

## Product scope

- **Windows is first-class.** `pkg/ui/win` provides D3D12 + DirectWrite + Win32/DComp +
  UIA with zero external DLLs. `vein` ships hardened Win32 C shims (`win_native.c`,
  `win_hotkeys.c` with consuming `WH_KEYBOARD_LL`) and Blood wrappers for private
  atomic writes, Named Pipe IPC, `SendInput`, `ShellExecuteW`, cursor/PoE 2
  foreground detection, XInput gamepad (`win_gamepad.blood`), HKCU Native Messaging
  registration, and panel origin control.
- **Linux/Hyprland uses native `zwlr_layer_shell_v1`.** `FloatingPanel` popups open via
  `ui.Window.open_layer` (`WaylandLayer.Overlay`, `exclusive_zone: -1`, `keyboard: .OnDemand`)
  with Hyprland cursor-anchored margins, daemon hide/show (tray resident by default),
  a click-through `300×340` transparent startup splash HUD (`OverlayHud`), evdev
  gamepad (`linux_gamepad.blood`), and a custom `StatusNotifierItem` tray in
  `blood/vein_platform/linux_tray.c` + `tray.blood` (wired directly in `main.blood`).
- **Right click is opt-in; horizontal scroll is not a requirement.** The overlay uses
  left click, vertical scroll, and keyboard/controller cycling as primary input;
  right-click mod exclusion is exposed opt-in via `right_click_exclude_mod` (default `false`).

## Pins and toolchain

- Blood packages are pinned to official **`v0.0.23`** (`f3fc22cb0beab5bef698feaf274a7d472deb61af`)
  in `blood/*/package.blood` and locked in `blood/package.lock` (17 verified deps,
  including `fuzzy`, `motion`, `color`, `noise`, `html`, `http`, `tls`, `image`, `verify`).
- Nix builds and dev shells use [`github:grisetio/blood-nix`](https://github.com/grisetio/blood-nix)
  pinned to **`40f6e6e652f96ac43daf1692b8e2359e31df7a5c`** (`blood` `0.0.23` +
  `blood-ui` with `wgpu-native` **`v29.0.1.1`**). `blood-ui` splits outputs into
  `${blood-ui}/lib` and `${blood-ui.dev}/include` and must stay in `buildInputs`
  (never `nativeBuildInputs` or devShell `packages`).
- **Always run inside `nix develop path:.`**: the host `PATH` may carry an older
  `blood` (`0.0.22`).
- `blood/vendor/ui` and `blood/vendor/abi` are synced from `f3fc22cb` with Wave 1
  and Wave 2 cherry-picked backports (upstream `compiler/check/provide/policy.blood:52`
  still disallows `Cap.Unsafe` for external `.blood/pkgs/*` dependencies, so local
  vendoring remains required).
- `blood/cc.sh` expands Blood's `@response-file` link invocations for wrapped compilers.
- `blood/scripts/ui-cc.sh` builds the native Linux `pkg/ui` host against Clang,
  `wgpu-native` **`v29.0.1.1`** (via `VEIN_WGPU_INCLUDE`/`VEIN_WGPU_LIB` from `blood-ui`
  or `VEIN_WGPU_PREFIX` fallback), and Wayland/XCB/xkbcommon/FreeType/Fontconfig/HarfBuzz.
- `site/wasm/build.sh` runs `blood check`/`blood test` inside `nix develop path:.`
  (`0.0.23`) and compiles two zero-import WASM modules:
  - `site/public/vein-web.wasm` (~131 KB, FX & parser engine from `site/wasm/`),
  - `site/public/vein-ui.wasm` (~2.9 MB, 1:1 `pkg/ui/web` overlay from `blood/vein_web_ui`).

### Upstream Blood Sync Checkpoint

| Date | Commit (`anomalyco/blood`) | Notes |
|---|---|---|
| 2026-12-24 | `0d07ddcf89721ce27cff19f8a346029fc0f28937` (`v0.0.22`) | Initial `v0.5.0` pin + manual local patches `033f14b0`, `100ed29d` |
| 2026-12-25 | `08618a7c632b406c9baa69cd545212b9c7b51a90` (`dev`, `#4428`) | Full sync of locked deps + `vendor/ui` + `vendor/abi` + `flake.nix` on `blood 0.0.22` |
| 2026-12-25 | `f3fc22cb0beab5bef698feaf274a7d472deb61af` (`v0.0.23`) | Upgraded to official `v0.0.23`, switched `flake.nix` to `grisetio/blood-nix`, synced `vendor/ui` + `vendor/abi` + CI/Release workflows, added focus-owned `View.on_key` for `#4975` |
| 2026-12-26 | `c4ef158a0` (`dev`, Wave 1 backport) | Cherry-picked 4 `pkg/ui` commits (`5e1ab940b`, `a70fa8c62`, `a6cfff92a`, `a79a023c6`) into `vendor/ui` (`a2669de` / `2147241`) |
| 2026-12-26 | `50ed22310` (`dev`, Wave 2 `a6fb00a`) | Bumped `blood-nix` to `40f6e6e`; backported 20 `v0.0.23`-compatible `ui`/`abi` commits into `vendor/ui` & `vendor/abi`; updated `site/wasm/build.sh` to run inside `nix develop` |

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
- **`blood/vendor/ui/web/surface.blood`**: local `Surface.invalidate` helper
  marking `s.win.pending` for a full `draw` rebuild on the next `step` (called by
  `blood/vein_web_ui/web_ui.blood`).
- All prior `033f14b0` / `100ed29d` patches are included directly via the `v0.0.23` (`f3fc22cb`) sync.

### Cherry-picked upstream `pkg/ui` commits — Wave 1 (`a2669de` / `2147241`)

- **`5e1ab940b` (`#299`)**: right/middle-click delivery via `HostEvent.mods`
  (`UI_BUTTON_LEFT`/`UI_BUTTON_RIGHT`/`UI_BUTTON_MIDDLE`, `UI_BUTTON_SHIFT`,
  `UI_BUTTON_MASK`) across `ui_host_abi.h`, `shell_linux.{h,c}`,
  `wayland_linux.c`, `x11_linux.c`, and `win/shell_win.c` (with left-only guard
  in `field/host.blood`). Vein exposes opt-in `right_click_exclude_mod`
  (default `false`).
- **`a70fa8c62` (`#6069`)**: Wayland clipboard polling past 50 ms slices via
  `wl_clip_poll_fd` / `wl_clip_read_fd` / `wl_clip_flush_receive` with monotonic
  deadline and `EINTR` retry (`wayland_linux.c`).
- **`a6cfff92a` (`#4250`)**: `wgpuInstanceEnumerateAdapters` guard in
  `wgpu_linux.c` before `wgpuInstanceCreateSurface` (preserving Vulkan/GL fallback).
- **`a79a023c6` (`#5612`)**: dynamic image instance buffer growth past
  `INITIAL_IMAGE_INSTS` (`1024`) in `wgpu_linux.c` and `win/d3d12_win.c`.

### Backported upstream `../blood` commits — Wave 2 (`a6fb00a`, `f3fc22cb..50ed22310`)

20 `v0.0.23`-compatible commits backported into `blood/vendor/ui` and `blood/vendor/abi`:

`9c4255da0`, `347591ec1`, `52b5b1f28`, `e37333774`, `ac8241a76`, `b1d10bbc6`,
`7c0f86336`, `9f32e82f2`, `c2cac4f5b` (Linux WGSL half only), `c5b392483`,
`a9d1b3d2c`, `b2ca53ad4`, `50211dde6`, `3a1c95bff`, `ec29b9a71`, `cb58b763d`,
`f16d2eaf3`, `a7d7e6e7b` (vertical-only), `40c198721`, `e5fd6f14e`.

> [!IMPORTANT]
> **`size_milli` 1/64 pt scaling:** Wave 2 updates `blood/vendor/ui/gpu/abi.blood`,
> `host/text.blood`, `inspect/audit.blood`, `linux/shell_linux.c`, and
> `linux/text_linux.c` to pack text/icon sizes at **1/64 pt** (`size_milli / 64.0`).
> `site/src/ui-web/render.js` must divide `RUN.sizeMilli` by `64` (updated by Wave 2
> `guards-hardener`) instead of the old `/ 16`.

**Skipped upstream commits — Next Release (`v0.0.24`) Sync Checklist:**

1. **Blocked on `v0.0.24` `pkg/ui` / `pkg/abi` package splits & compiler APIs** (re-evaluate as soon as `grisetio/blood-nix` ships `v0.0.24` and we bump `package.blood` pins):
   - `3582db74e` — `ui/app`: route `ui.QUIT_APP` once past `on_close` and `ClosePolicy` (touches `pkg/ui/app/runner.blood`; `v0.0.23` vendor has `app.blood`).
   - `c07fba1e2` — `ui,ui.web`: reuse `ui.Wakeup` and `std.i64` bounds (requires `ui.Wakeup`, absent in `v0.0.23`).
   - `d6822a0b1` — `ui`: remove 1023-byte IME cap and 16-slot commit queue drop (1,767-line ABI rewrite across `ui_ime.h`, `wayland_linux.c`, `shell_linux.c`, `shell_win.c`, `field/host.blood`, `host/abi.blood`, `window/shell.blood`).
   - `f7dfc9372` — `ui`: block controls behind a modal when they cross window edge (requires `FrameSpan` / `backdrop_covers` / `shown.style[i].overlay` refactors in `a11y.blood` & `projection.blood`).
   - `e60038ddd` — `ui`: clear stale non-Scroll vertical stretch and guard scroll edges (depends on `7aced19aa` horizontal overscroll + `458d17afc` vertical overscroll outset).
   - `e03d95cc5` — `ui`: reuse `pkg/motion` springs and tokens directly (`ui.motion` → `motion`).
   - `1cf058c12` — `ui,gpu`: back `ui.render_plan.LeaseTracker` with `gpu.LeaseTracker` (new `gpu` dep).
   - `a83ada0ec`, `00fd0c8d2`, `226908d78`, `3634d4f3a` — `pkg/abi` fixes depending on earlier `v0.0.24` `pkg/abi` refactors (`9bb45dd63` / `b96dc0b42` / `eb59945a0`).
2. **Deferred Windows ABI / DXIL rewrite series** (require full vendor sync + Windows CI verification + DXIL shader recompile; no MinGW/MSVC locally):
   - `c2cac4f5b` (Windows DXIL half only; Linux WGSL half is already backported) — `win/shaders.hlsl` + `shaders_dxil.inc` diverged due to `6545` / `6649`.
   - `acf376f79` — `ui/win`: multi-window poll, wake, HUD lifecycle, and window chrome.
   - `8a9d5c0f0` — `ui/win`: wheel scroll lines, live-resize on DPI change, OS appearance.
   - `699bd57f1` — `ui/win`: Segoe UI Variable optical sizing, `field_offsets`, growable text buffers.
   - `622245efc` — `ui/win`: snap 1:1 images and fractional-DPI hairlines, Mica sidebar.
   - `b61bc6fb7` — `ui/win`: Segoe Fluent Icons, true `wght=500`, UIA/clipboard polish.
   - `9f145d3d2` — `ui/win`: DirectWrite ClearType 3x1 with D3D12 dual-source blending.
   - `c9a59eb35` — `ui/win`: live screenshot readback, DComp alpha fix, HLSL shader reload.
3. **Note when syncing `v0.0.24`:** Re-apply our 3 local patches (`wgpu_linux.c` `WGPUInstanceExtras` + `BLOODCHECK_WGPU_LOG`, `text_linux.c` 16-slot Fontconfig fallback, `web/surface.blood` `Surface.invalidate`), verify `site/src/ui-web/render.js` still matches `vendor/ui/web/js/render.js` (`sizeMilli / 64`), and run `bash site/wasm/build.sh` + `just ci` + Windows CI before tagging.

## Progress (`v0.8.1`)

| Area | Target | Status | Notes |
|---|---|---|---|
| `vein_core` | `blood/vein_core` | `done` | Parser + 10-language locale engine (`en`, `de`, `fr`, `es`, `pt`, `ru`, `ja`, `ko`, `th`, `cmn-Hant`), `smart_rules.blood` / `smart_rules_v2.blood`, `loot_filter.blood`, O(1) circular eviction in `telemetry.blood`, 18 dead legacy FFI functions removed, `pkg/verify` proofs, 4 `@budget(max_heap_allocs: 0)` wrappers in `verify_tests.blood` |
| `vein_trade` | `blood/vein_trade` | `done` | models + localized trade URL helpers, HTTP status/CF header checks before `resp.text()?`, hardened `fs_private.c` (`O_CLOEXEC`, `EINTR`, `lstat`/`S_ISDIR`, parent `fsync`), `poe2scout`, economy cache, wealth snapshots, 14 core currency icons, updater, **`mock_http_tests.blood` (DONE)** |
| `vein_platform` | `blood/vein_platform` | `done` (Linux + Windows) | Hardened `fs_private.c`, `linux_native.c`, `linux_tray.c` (`sd_bus_error_free`, `pipe2`), `win_native.c` (pipe timeout stack-UAF fix, >64 KiB clipboard), `win_hotkeys.c` (`WH_KEYBOARD_LL`); Linux evdev + Windows XInput gamepad; UTF-8-safe truncation in `settings.blood`; Sidekick settings (`right_click_exclude_mod`, stash scroll, extra hotkeys) |
| `vein_overlay` | `blood/vein_overlay` | `done` | `pkg/fuzzy` Smith-Waterman item search ranking, `ModFilterBuildOptions` / `NumericFieldOptions`, Magic+Pseudo rarity eligibility, Smart Relax, query builder, `search_cache`, `budget_tests.blood` (`@budget(max_heap_allocs: 0)`) |
| `vein_app` | `blood/vein_app` | `done` | Obsidian-crimson UI, `300×340` click-through splash HUD, Awakening ritual + 4-step onboarding, `Screen.Wealth`, Telemetry & Whisper Mini-HUD, gamepad hints, UTF-8-safe `diagnostics.blood`, integer-mod periodic FX (no `f32` drift), expanded `@budget` suites in `onboarding_tests.blood`, `search_cache` wired into `window_ops`/`model_settings` |
| `vein_tool` | `blood/vein_tool` | `done` | Blood-native `guards.blood` (boundaries, rev pin, lockfile rev parity, empty lint allowlist, expanded UI event-loop guard, file/folder limits, expanded private-string scan, CI/justfile lint coverage), `dep_budget.blood`, `sync_stats.blood` |
| `vein_chrome_sync` | `blood/vein_chrome_sync` | `done` (Linux + Windows) | Auto-registered `io.vein.sync` host; hardened `unix_ipc.c` on Linux, Named Pipe `\\.\pipe\vein_ipc` on Windows; serialized MV3 `syncNow` in `extensions/chrome-sync/background.js` |
| `vein_web_ui` | `blood/vein_web_ui` | `done` | 1:1 `pkg/ui/web` overlay compiled to `site/public/vein-ui.wasm` (~2.9 MB, 0 host imports); `economy_rev` cache bump fixed in `eb62eed`; strict-linted in Wave 2 |
| `vein_web` / `site` | `site/` (`vein.luxus.ai`) | `done` | Pure Blood-WASM FX & PoE 2 parser engine (`vein-web.wasm`, ~131 KB, 0 host imports) + hardened `site/src/{wasm,fx-canvas,playground,worker}.ts` + Cloudflare Workers showcase |
| `promo_video` | `blood/promo_video` | `done` | Deterministic 10s 1080p60 showcase generator (`"PURE BLOOD POWERED"` label fixed in `ff63899`) |

## Improved / Working at `v0.0.23` (`f3fc22cb`) + Wave 1/2 Backports

1. **Wayland layer-shell overlay** (`zwlr_layer_shell_v1`) — full-canvas overlay with cursor-anchored placement and keyboard exclusivity works on Hyprland.
2. **Wayland & X11 cursor shapes + rotated display size** — `wp_cursor_shape_device_v1` on Wayland and core X11 cursor font glyphs (`#4745`) on X11, plus rotated display size fixes.
3. **Wayland IME** — routed through `EV_PREEDIT` / `EV_COMMIT`.
4. **Symbol / file / emoji icons & shaped glyphs on Linux** — `linux_lower_icons` works without a BGRA8 atlas; glyph atlas allows up to 2048px (`#4627`) and shaped-glyph scratch buffer grows past 4096 (`#4603`).
5. **Single-line text fields, focused-key priority & Linux scroll** — `033f14b0`, `100ed29d`, `#4975` (focus-owned `View.on_key` bindings in `view_item_search.blood`), and `#4477`.
6. **`grisetio/blood-nix` hermetic Nix builds** — `40f6e6e` supplies `blood` `0.0.23` + `blood-ui` (`wgpu-native 29.0.1.1`).
7. **Right/middle-click delivery** (`5e1ab940b`, `#299`) across Wayland, X11, and Win32; opt-in via `right_click_exclude_mod`.
8. **Wayland clipboard polling (`a70fa8c62`), wgpu adapter guard (`a6cfff92a`), dynamic image buffers (`a79a023c6`), and 20 Wave 2 `ui`/`abi` backports (`a6fb00a`)**.

## Planned / Later Improvements (Linux & `pkg/ui`)

1. **Wayland horizontal scroll** (`wayland_linux.c`) — still vertical axis (`WL_POINTER_AXIS_VERTICAL_SCROLL`) only.
2. **Per-rect click-through (`blood_ui_set_overlay_hits`)** (`shell_linux.c`) — still a no-op returning `1uLL`; full-surface `ignores_mouse` works.
3. **Full-color BGRA8 icon atlas (`UI_CAP_ICONS`) & blur/frost (`QUAD_FROST`)** — `UI_CAP_GLASS` / `QUAD_FROST` remain macOS-only and `UI_CAP_ICONS` stays unset. Vein uses `sh.upload_image` for PoE 2 icons and procedural obsidian-crimson glow.
4. **AT-SPI2 accessibility (`UI_CAP_A11Y`)** — still gated off (`UI_LINUX_A11Y_ENABLED == 0`).

## Upstream Blockers & Verification Backlog

1. **Upstream `pkg/ui/desktop` on Linux**: `pkg/ui/desktop/desktop_stub.c` still returns `BLOOD_DESKTOP_ERR_UNSUPPORTED` on Linux and Windows. Vein keeps its Linux SNI tray (`vein_platform/linux_tray.c` + `tray.blood`), detached `xdg-open` launcher, and Win32 tray/opener.
2. **Un-vendoring `vendor/ui`**: still blocked upstream by external-dep `Cap.Unsafe` policy in `compiler/check/provide/policy.blood:52`.
3. **Full `v0.0.24` migration**: deferred until the Windows ABI/DXIL series and `pkg/abi` / `ui.motion` package splits are ready upstream.
4. **Live Windows runtime check**: CI compiles against Win32/D3D12, but runtime behavior (`WH_KEYBOARD_LL`, `SendInput`, Named Pipe IPC, XInput gamepad, DPI scaling, Chrome HKCU sync) still warrants interactive desktop verification.
5. **Blood `v0.0.23` cache housekeeping**: upstream moved default workspace stores from `<repo>/.blood/` to `<cache>/v1/ws/<key>/f36/` (`v1/pkgs/` for locked deps); CI/tooling should avoid assuming `.blood/` is the active cache directory.
6. **Resolved:** *Mock HTTP tests* (`blood/vein_trade/mock_http_tests.blood`) — **DONE** in Wave 1 (`e81f228`).
