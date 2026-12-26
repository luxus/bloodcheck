# AGENTS.md — `vein`

**Vein — PoE 2 Price Checker written in Blood.**

Native Path of Exile 2 price checker for Linux (Hyprland/Wayland) and Windows,
written entirely in Blood (`.blood`) with the vendored `pkg/ui` toolkit.

Profile: **`docs/engineering-core.md` (`Strict`)**.

> [!WARNING]
> **Toolchain trap:** the host `PATH` may contain an older `blood` (e.g.
> `0.0.22`). Run **every** `blood`, `just`, and build command inside
> `nix develop path:.`, which provides Blood **`v0.0.23`** and `blood-ui`
> (`wgpu-native v29.0.1.1`) via `grisetio/blood-nix` (`40f6e6e`).

## Read First, in Order

1. `docs/engineering-core.md` — rule core (`Strict` profile).
2. `docs/code-quality.md` — bug-to-enforcer registry and trust boundaries.
3. `docs/blood-ui-gaps.md` — live migration ledger, Wave 2 backports, and remaining `pkg/ui` platform gaps.

## Workspace

| Package | Tier | Responsibility |
|---|---|---|
| `vein_app` | First-Party (`strict`) | Native overlay binary: `Window.open(OverlayHud)`, clipboard price check, listings, hotkeys, tray, telemetry, wealth, onboarding, gamepad. |
| `vein_overlay` | First-Party (`strict`) | Pure overlay logic: `ParsedItem` → `TradeSearchRequest`, `ModFilterRow`, Smart Relax, `pkg/fuzzy` item search, market analysis. |
| `vein_trade` | First-Party (`strict`) | GGG `trade2` client, models, cookie/header store, `poe2scout`, economy cache, wealth snapshots, icons, updater. |
| `vein_platform` | First-Party (`strict`) | Settings, hotkeys, gamepad (Linux evdev / Windows XInput), geometry, Steam discovery, `Client.txt` tailing, SNI/Win32 tray, private atomic writes. |
| `vein_core` | First-Party (`strict`) | PoE 2 clipboard parser, 10-language locale engine, stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones, telemetry, loot filter parser. |
| `vein_tool` | First-Party (`strict`) | Repository guardrails (`guards`), dependency budget (`dep-budget`), and stat alias sync (`sync-stats`). |
| `vein_chrome_sync` | First-Party (`strict`) | Standalone Chrome Native Messaging host (`io.vein.sync`). |
| `vein_web_ui` | First-Party (`strict`) | 1:1 `pkg/ui/web` Blood-WASM overlay compiled to `site/public/vein-ui.wasm` (zero host imports). |
| `promo_video` | First-Party (`strict`) | Deterministic 10s 1080p60 showcase video generator. |
| `vendor/ui`, `vendor/abi` | Vendored | `pkg/ui` (plus `web`, `authority`, `doc`, `handoff`, `render_plan`, `tokens`) and `abi`, synced from Blood `v0.0.23` (`f3fc22cb`) plus documented Wave 1/2 backports. Do not edit unless backporting an upstream fix or patching `wgpu_linux.c`. |
| `site/` (`vein_web`) | First-Party (`strict`) | Pure Blood-WASM FX/parser engine (`site/wasm/build.sh` → `site/public/vein-web.wasm` + `vein-ui.wasm`) and Cloudflare Workers showcase (`vein.luxus.ai`, `cf` CLI + `cloudflare.config.ts`). |

Dependency direction: `vein_app` → `vein_overlay`, `vein_trade`,
`vein_platform`, `vein_core`. Library packages never depend on `vein_app`, `ui`,
`vein_tool`, `vein_chrome_sync`, or `promo_video`; `vein_core` never depends on
`vein_trade`, `vein_platform`, or `vein_overlay`.

## Common Mistakes & Anti-Bug Rules

- **Zero lint suppressions.** Keep `blood/blood-lint.json` clean (`"allow": []`
  in Wave 2 hardening); fix findings at the root instead of adding allowlist
  entries or widening visibility. Mark affine handle structs properly.
- **Zero-copy & value types on hot paths.** Prefer `[u8]` views, `get_view`,
  `Bytes`, and `@derive(Copy)` for small PODs over cloning strings or `Vec`s in
  loops. Guard hot helpers with `@budget(max_heap_allocs: 0)` tests where
  possible.
- **Never block the UI event loop.** Keep filesystem, process, HTTP/TLS, FFI
  I/O, and `sleep` calls out of `view_*.blood`, `vein_fx.blood`,
  `widgets.blood`, `palette.blood`, and `scroll_follow.blood`; route side
  effects through `Effect` → `worker.blood` / `worker_bg.blood`.
- **C-shim safety.** Always use `O_CLOEXEC`, retry `EINTR`, verify non-symlink
  regular files (`lstat` / `S_ISDIR`), `fsync` parent directories on atomic
  writes, free D-Bus errors (`sd_bus_error_free`), avoid returning pointers to
  stack buffers across timeouts, and handle >64 KiB clipboard payloads safely.
- **UTF-8 safety.** Never slice strings at raw byte offsets for redaction or
  truncation; split on valid UTF-8 codepoint boundaries (see
  `blood/vein_app/diagnostics.blood` and `blood/vein_platform/settings.blood`).
- **File size & shape.** Keep every `.blood` and `.c` file `<= 1500` lines and
  every package directory `<= 40` `.blood` files.
- **Keep `site/src/ui-web/render.js` in sync** whenever `blood/vendor/ui/`
  changes run packing/encoding formats (for example `size_milli` 1/64 pt
  scaling: `sizeMilli / 64`).
- **Check web targets when changing shared UI/parser code:** lint
  `vein_web_ui`, run `bash site/wasm/build.sh` (verifies zero host imports),
  and run `cd site && npm run typecheck`.
- **Rules first, engine second.** Put preselect, pseudo-stat, and filter
  defaults in `blood/vein_app/data/smart_rules.json` / `ee2_parity.json`, not
  ad-hoc branches in `vein_overlay` or `vein_app`.
- **No Rust, no Cargo.** Only `.blood`, C shims, vendored UI C, the MV3 Chrome
  extension, and the `site/` TypeScript/Workers frontend.

## Rules

| Rule | Enforcer |
|---|---|
| Type safety, zero warnings, zero `allow` suppressions | `blood check` + `blood lint` + `blood/blood-lint.json` (`just blood-check`) |
| Strict package boundaries & single pinned Blood release (`v0.0.23` / `f3fc22cb`) | `blood/package.lock` + `vein_tool guards` (incl. lockfile rev parity) |
| No blocking I/O, FFI/net needles, or `sleep` inside UI view/FX/widget/palette/scroll modules | `vein_tool guards` (`check_view_event_loop_guards`) |
| No Rust, no Cargo | `vein_tool guards` (`run_all_checks`) |
| Rules first, engine second | `docs/engineering-core.md` (rule 7), `blood/vein_core/smart_rules*.blood` |
| File size (`<= 1500`), folder shape (`<= 40`), no private paths/hosts/CGNAT IPs | `vein_tool guards` |
| Parser/spec/concurrency & zero-alloc invariants | `blood test` (`pkg/verify`, property tests, `@budget(max_heap_allocs: 0)`) |

## Verification

Run inside `nix develop path:.` before reporting a change complete:

- `nix develop path:.` — Blood `v0.0.23` + `blood-ui` (`wgpu-native` v29.0.1.1) via `grisetio/blood-nix` `40f6e6e` (keep `blood-ui` in `buildInputs`, never `nativeBuildInputs` or devShell `packages`)
- `nix develop path:. -c just blood-check` — `blood check` + `blood lint` (incl. `vein_web_ui`)
- `nix develop path:. -c just blood-dead` — dead-code audit (added in Wave 2 `guards-hardener`)
- `nix develop path:. -c just blood-test` — `blood test` (`pkg/verify` proofs, mock-HTTP tests, `@budget` suites)
- `nix develop path:. -c just blood-guards` — repository guardrails + dependency budget
- `nix develop path:. -c just vein-app` — native overlay binary (`blood/target/vein`)
- `nix develop path:. -c just vein-chrome-sync` — Chrome Native Messaging host (`blood/target/vein-chrome-sync`)
- `bash site/wasm/build.sh` — rebuilds & zero-import-checks `vein-web.wasm` and `vein-ui.wasm` inside `nix develop`
- `cd site && npm run typecheck` — TypeScript check for the `vein.luxus.ai` showcase
- `nix build path:.#default` — full hermetic Nix package build

UI host changes must additionally be verified live on a real Wayland (Hyprland)
or Windows desktop; headless build environments cannot open a GPU window.
