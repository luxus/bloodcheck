# Code Quality & Bug-to-Enforcer Registry

This document maps standing `bloodcheck` engineering rules to their automated
enforcers.

| Rule | Enforcer |
|---|---|
| No panics in production code (`unwrap`/`expect` denied) | `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]` in every crate root (tests allowed via `#![cfg_attr(test, allow(...))]` outside `bloodcheck-overlay`) |
| Workspace safety lints (`unsafe_op_in_unsafe_fn`, `unused_must_use`, `dbg_macro`, `undocumented_unsafe_blocks`) | Root `Cargo.toml` `[workspace.lints]` + `cargo clippy --locked --workspace --all-targets -- -D warnings` |
| Strict dependency direction (`parser`, `trade`, `platform` have no `bloodcheck-*` or `rune*` deps) | `check_crate_boundaries` in `blood/bloodcheck_tool/guards.blood` |
| Single `anomalyco/rune` revision pin across all manifests | `check_rune_rev_pin` in `blood/bloodcheck_tool/guards.blood` |
| No blocking I/O, network, process spawn, or `sleep` on the UI event loop | `check_event_loop_guards` in `blood/bloodcheck_tool/guards.blood` (move into `/// Worker body` or `std::thread::spawn`) |
| Zero automated UI tests (`#[test]`, `#[cfg(test)]`, `tests/`) in `bloodcheck-overlay` | `check_no_ui_tests` in `blood/bloodcheck_tool/guards.blood` (UI is verified live on Hyprland) |
| Windows release binaries use GUI subsystem (`windows_subsystem = "windows"`) | `check_windows_gui_subsystem` in `blood/bloodcheck_tool/guards.blood` (opt into console with `--console`; CLI subcommands attach parent console) |
| File size (`<= 1500` lines) and folder shape (`<= 40` `.rs` files/dir) | `check_file_sizes` and `check_folder_shapes` in `blood/bloodcheck_tool/guards.blood` |
| No private hostnames, CGNAT IPs, or personal `/home/<user>` paths (in `crates/`, `blood/`, and any `scripts/`) | `check_private_strings` in `blood/bloodcheck_tool/guards.blood` |
| No WebView/Electron/unwanted TLS or codec crates in `bloodcheck-overlay` | `blood/bloodcheck_tool/dep_budget.blood` (`cargo tree --locked -p bloodcheck-overlay --edges normal`, fail-closed) |
| Overlay lifecycle, rate-limiter, and Smart Preselect v2 invariants | `blood/bloodcheck_core/*_verify_tests.blood` (`pkg/verify` BFS models, mutation gates, and shrinking property tests) |
| Reproducible builds | Committed `Cargo.lock`, `--locked` in `justfile`, `.cargo/config.toml`, and CI |

## Honest Error Variants

Error types must name the real cause rather than collapsing distinct failures:

- `bloodcheck-trade::TradeError`: keep `CloudflareChallenge` (`403`),
  `RateLimited` (`429` with `Retry-After`), `SessionExpired` (`401`), and
  `Network` strictly separate.
- `bloodcheck-platform::PlatformError`: distinguish `UinputPermissionDenied`,
  `HyprlandUnavailable`, `ClipboardUnavailable`, and `Timeout`.

## Trust Boundaries (Phase 2/3+)

- External URLs & redirects: disable automatic redirects (`max_redirects(0)`),
  validate `https` scheme and allowed origins on every hop, reject userinfo
  tricks.
- Response bodies & config files: enforce hard byte caps (`take(MAX + 1)`)
  before decoding; write config/cookie files atomically with `0600` file /
  `0700` directory modes.
- Serde hygiene: never combine `#[serde(default)]` with `skip_serializing_if`
  on a `bool`.
- State machines: model the price-check lifecycle as explicit enums rather than
  parallel `bool`/`Option` flags.
- Threading: never read UI-thread state from worker threads; send results back
  through the app dispatcher.
- Testing: prefer invariant and property tests over hand-computed examples, and
  use `tempfile::tempdir()` for hermetic filesystem tests.
