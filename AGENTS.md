# AGENTS.md — `bargain_poe2`

Native Path of Exile 2 price checker for Linux (Hyprland/Wayland) in Rust +
`anomalyco/rune`.

Profile: **`docs/engineering-core.md` (`Strict`)**.

## Read First, in Order

1. `docs/engineering-core.md` — rule core (`Strict` profile).
2. `docs/code-quality.md` — bug-to-enforcer registry and trust boundaries.

## Workspace Crates

| Crate | Tier | Responsibility |
|---|---|---|
| `bargain-parser` | First-Party (`strict` lints) | Rust FFI shell around Blood `bargain_core` PoE 2 clipboard item parser, stat matcher, pseudo-stat aggregator, Smart Preselect v2, anointment decoder, waystone classifier, and `Client.txt` line parser. |
| `bargain-trade` | First-Party (`strict` lints) | GGG `trade2` API client, rate limiter, `poe2scout`, manual cookie/header store, Cloudflare detection. |
| `bargain-platform` | First-Party (`strict` lints) | Linux OS layer: Hyprland IPC, global hotkeys, `/dev/uinput` injection, clipboard & Gamescope bridge, Steam discovery. |
| `bargain-overlay` | First-Party (`strict` lints, no UI tests) | `bargain_poe2` binary (`anomalyco/rune` Wayland layer-shell overlay, tray, settings, workflow state machine). |

Dependency direction: `bargain-overlay` -> `bargain-parser`, `bargain-trade`,
`bargain-platform`. The three library crates never depend on each other or on
`rune*`.

## Blood Workspace (`blood/`)

| Package | Responsibility |
|---|---|
| `bargain_tool` | Native repository guardrails (`guards`), dependency budget (`dep-budget`), and stat alias sync (`sync-stats`). Replaces the retired Python `scripts/*.py` helpers. |
| `bargain_core` | Linux `staticlib` engine backing `bargain-parser` and `bargain-trade`'s rate-limit helpers, plus exhaustive `pkg/verify` BFS models, mutation gates, and shrinking property tests for `RateLimiter`, `OverlayState`, and Smart Preselect v2. |
| `bargain_chrome_sync` | Standalone Linux Chrome Native Messaging host (`io.bargain_poe2.sync`). |
| `promo_video` | Deterministic 10s 1080p60 showcase video generator. |

## Key Rules and What Enforces Them

| Rule | Enforcer |
|---|---|
| No `unwrap`/`expect`/`dbg!` and `clippy::pedantic` clean | Crate-root & workspace lints + `just clippy` |
| Strict crate boundaries & single `anomalyco/rune` rev pin | `blood/bargain_tool/guards.blood` (`bargain-tool guards`) |
| No blocking I/O / `sleep` on the `bargain-overlay` event loop | `blood/bargain_tool/guards.blood` (`/// Worker body` / `std::thread::spawn`) |
| Zero UI tests inside `crates/bargain-overlay/` | `blood/bargain_tool/guards.blood` |
| No WebView/Electron/forbidden crates in binary dependency graph | `blood/bargain_tool/dep_budget.blood` (`bargain-tool dep-budget`) |
| File size (`<= 1500` lines), folder shape (`<= 40` `.rs`), no private paths/hosts | `blood/bargain_tool/guards.blood` |
| Concurrency/state-machine & preselect invariants | `blood/bargain_core/*_verify_tests.blood` (`blood test`) |

## Non-Negotiable Verification

Run `just ci` before reporting any change complete:

- `just scripts` (`blood-check`, `blood-test` including `pkg/verify` proofs, and `blood-guards`)
- `just fmt` (`cargo fmt --all --check`)
- `just clippy` (`cargo clippy --locked --workspace --all-targets -- -D warnings`)
- `just test` (`cargo nextest` or `cargo test --locked --workspace`)

Overlay UI changes must additionally be verified live on Hyprland.
