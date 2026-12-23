# AGENTS.md — `bloodcheck`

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
| `bloodcheck_app` | First-Party (`strict`) | Native overlay binary: `Window.open(OverlayHud)`, clipboard price check, listings, hotkeys. |
| `bloodcheck_overlay` | First-Party (`strict`) | Pure overlay logic: `ParsedItem` → `TradeSearchRequest` (rarity/corruption, gear filters, stat groups). |
| `bloodcheck_trade` | First-Party (`strict`) | GGG `trade2` client, models, cookie/header store, `poe2scout`, Cloudflare/rate-limit handling. |
| `bloodcheck_platform` | First-Party (`strict`) | Settings, hotkey parsing/matching, geometry, Steam discovery, `Client.txt` tailing, private atomic writes. |
| `bloodcheck_core` | First-Party (`strict`) | PoE 2 clipboard parser, stat matcher, pseudo stats, Smart Preselect v2, anointments, waystones. |
| `bloodcheck_tool` | First-Party (`strict`) | Repository guardrails, dependency budget, stat alias sync. |
| `bloodcheck_chrome_sync` | First-Party (`strict`) | Standalone Chrome Native Messaging host (`io.bloodcheck.sync`). |
| `promo_video` | First-Party (`strict`) | Deterministic 10s 1080p60 showcase video generator. |
| `vendor/ui`, `vendor/abi` | Vendored | `pkg/ui` and its `abi` dependency, pinned for the vendored native host. Do not edit unless patching an upstream manifest. |

Dependency direction: `bloodcheck_app` → overlay, trade, platform, core.
Library packages never depend on the app.

## Rules

| Rule | Enforcer |
|---|---|
| No `unwrap`-style secrets, no `dbg` in shipped paths | Blood lints + review |
| Strict package boundaries; one pinned Blood dev revision for fetched packages | `blood pkg lock` + `bloodcheck_tool guards` |
| No blocking I/O or `sleep` inside UI callbacks | review (`main` does network between UI passes) |
| No Rust, no Cargo | repository layout (only `.blood`, C shims, and vendored UI C) |
| File size, folder shape, no private paths/hosts | `bloodcheck_tool guards` |
| Parser/spec/concurrency invariants | `blood test` (`pkg/verify`, property tests) |

## Verification

Run before reporting a change complete:

- `just blood-check` (`blood check` + `blood lint`)
- `just blood-test` (`blood test`, including `pkg/verify` proofs)
- `just blood-guards` (guardrails + dependency budget)
- `just blood-app` when touching the UI host or `pkg/ui` (requires wgpu-native)

UI host changes must additionally be verified live on a real Wayland (Hyprland)
or Windows desktop; the current build environment is headless and cannot open a
GPU window.
