# AGENTS.md — `vein`

**Vein — PoE 2 Price Checker written in Blood.**

Native Path of Exile 2 price checker for Linux (Hyprland/Wayland) and Windows,
written entirely in Blood (`.blood`) with the vendored `pkg/ui` toolkit.

Profile: **`docs/engineering-core.md` (`Strict`)**.

## Read First, in Order

1. `docs/engineering-core.md` — rule core (`Strict` profile).
2. `docs/code-quality.md` — bug-to-enforcer registry and trust boundaries.
3. `docs/blood-ui-gaps.md` — live migration ledger and remaining `pkg/ui` platform gaps.

## Workspace

| Package | Tier | Responsibility |
|---|---|---|
| `vein_app` | First-Party (`strict`) | Native overlay binary: `Window.open(OverlayHud)`, clipboard price check, listings, hotkeys. |
| `vein_overlay` | First-Party (`strict`) | Pure overlay logic: `ParsedItem` → `TradeSearchRequest` (rarity/corruption, gear filters, stat groups). |
| `vein_trade` | First-Party (`strict`) | GGG `trade2` client, models, cookie/header store, `poe2scout`, Cloudflare/rate-limit handling. |
| `vein_platform` | First-Party (`strict`) | Settings, hotkey parsing/matching, geometry, Steam discovery, `Client.txt` tailing, private atomic writes. |
| `vein_core` | First-Party (`strict`) | PoE 2 clipboard parser, stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones. |
| `vein_tool` | First-Party (`strict`) | Repository guardrails, dependency budget, stat alias sync. |
| `vein_chrome_sync` | First-Party (`strict`) | Standalone Chrome Native Messaging host (`io.vein.sync`). |
| `promo_video` | First-Party (`strict`) | Deterministic 10s 1080p60 showcase video generator. |
| `vendor/ui`, `vendor/abi` | Vendored | `pkg/ui` and its `abi` dependency, synced from Blood `v0.0.23` (`f3fc22cb`) for the vendored native host. Do not edit unless patching an upstream manifest or `wgpu_linux.c`. |
| `site/` (`vein_web`) | First-Party (`strict`) | Pure Blood-WASM FX/parser engine (`site/wasm/build.sh` → `site/public/vein-web.wasm`) and Cloudflare Workers showcase (`vein.luxus.ai`, `cf` CLI + `cloudflare.config.ts`). |

Dependency direction: `vein_app` → overlay, trade, platform, core.
Library packages never depend on the app.

## Rules

| Rule | Enforcer |
|---|---|
| No `unwrap`-style secrets, no `dbg` in shipped paths | Blood lints + review |
| Strict package boundaries; one pinned Blood release (`v0.0.23`) for fetched packages | `blood pkg lock` + `vein_tool guards` |
| No blocking I/O or `sleep` inside UI view/FX modules | `vein_tool guards` (`check_view_event_loop_guards`) |
| No Rust, no Cargo | repository layout (only `.blood`, C shims, and vendored UI C) |
| Rules first, engine second — no hardcoded price-check/preselect workarounds | `docs/engineering-core.md` (rule 7), `docs/code-quality.md`, `blood/vein_core/smart_rules*.blood` |
| File size, folder shape, no private paths/hosts | `vein_tool guards` |
| Parser/spec/concurrency invariants | `blood test` (`pkg/verify`, property tests) |

## Verification

Run before reporting a change complete:

- `nix develop path:.` provides Blood `v0.0.23` and `blood-ui` (`wgpu-native` v29) via `grisetio/blood-nix` (keep `blood-ui` in `buildInputs`, never `nativeBuildInputs` or devShell `packages`)
- `just blood-check` (`blood check` + `blood lint`)
- `just blood-test` (`blood test`, including `pkg/verify` proofs)
- `just blood-guards` (guardrails + dependency budget)
- `just vein-app` when touching the UI host or `pkg/ui` (requires wgpu-native)
- `bash site/wasm/build.sh` when touching `site/wasm/`

UI host changes must additionally be verified live on a real Wayland (Hyprland)
or Windows desktop; the current build environment is headless and cannot open a
GPU window.
