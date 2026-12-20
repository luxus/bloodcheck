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
| `bargain-parser` | First-Party (`strict` lints) | Pure Rust PoE 2 clipboard item parser, stat matcher, and `Client.txt` line parser. Zero OS/network/UI dependencies. |
| `bargain-trade` | First-Party (`strict` lints) | GGG `trade2` API client, rate limiter, `poe2scout`, manual cookie/header store, Cloudflare detection. |
| `bargain-platform` | First-Party (`strict` lints) | Linux OS layer: Hyprland IPC, global hotkeys, `/dev/uinput` injection, clipboard & Gamescope bridge, Steam discovery. |
| `bargain-overlay` | First-Party (`strict` lints, no UI tests) | `bargain_poe2` binary (`anomalyco/rune` Wayland layer-shell overlay, tray, settings, workflow state machine). |

Dependency direction: `bargain-overlay` -> `bargain-parser`, `bargain-trade`,
`bargain-platform`. The three library crates never depend on each other or on
`rune*`.

## Key Rules and What Enforces Them

| Rule | Enforcer |
|---|---|
| No `unwrap`/`expect`/`dbg!` and `clippy::pedantic` clean | Crate-root & workspace lints + `just clippy` |
| Strict crate boundaries & single `anomalyco/rune` rev pin | `scripts/check_guards.py` |
| No blocking I/O / `sleep` on the `bargain-overlay` event loop | `scripts/check_guards.py` (`/// Worker body` / `std::thread::spawn`) |
| Zero UI tests inside `crates/bargain-overlay/` | `scripts/check_guards.py` |
| No WebView/Electron/forbidden crates in binary dependency graph | `scripts/check_dep_budget.py` |
| File size (`<= 1500` lines), folder shape (`<= 40` `.rs`), no private paths/hosts | `scripts/check_guards.py` |

## Non-Negotiable Verification

Run `just ci` before reporting any change complete:

- `just scripts` (`unittest`, `check_dep_budget.py`, `check_guards.py`)
- `just fmt` (`cargo fmt --all --check`)
- `just clippy` (`cargo clippy --locked --workspace --all-targets -- -D warnings`)
- `just test` (`cargo nextest` or `cargo test --locked --workspace`)

Overlay UI changes must additionally be verified live on Hyprland.
