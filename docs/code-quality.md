# Code Quality & Bug-to-Enforcer Registry

This document maps standing `vein` engineering rules to their automated
enforcers in the pure-Blood workspace (`blood/`).

| Rule | Enforcer |
|---|---|
| Type safety, ownership, and zero lint warnings/advices | `blood check && blood lint vein_tool vein_core vein_trade vein_platform vein_overlay vein_app vein_chrome_sync promo_video` (`just blood-check`) |
| Pure Blood repository (no `Cargo.toml`, no `crates/`) | `run_all_checks` in `blood/vein_tool/guards.blood` (`just blood-guards`) |
| Strict package boundaries (`vein_core`, `vein_trade`, `vein_platform`, `vein_overlay` never depend on `vein_app`, `ui`, `vein_tool`, `vein_chrome_sync`, or `promo_video`; `vein_core` never depends on `vein_trade`, `vein_platform`, or `vein_overlay`) | `check_blood_boundaries` in `blood/vein_tool/guards.blood` |
| Single 40-char `anomalyco/blood.git` revision pin across all manifests | `check_blood_rev_pin` in `blood/vein_tool/guards.blood` |
| No blocking filesystem, process, HTTP, or `sleep` calls in UI view/FX modules (`view_*.blood`, `vein_fx.blood`) | `check_view_event_loop_guards` in `blood/vein_tool/guards.blood` |
| No WebView/Electron/CEF/OpenSSL packages or untrusted git URLs in `blood/package.lock` | `check_blood_lock_text` in `blood/vein_tool/dep_budget.blood` (`vein-tool dep-budget` and `just blood-guards`) |
| File size (`<= 1500` lines on `.blood` & `.c`) and folder shape (`<= 40` `.blood` files/dir) | `check_blood_file_sizes` and `check_blood_folder_shapes` in `blood/vein_tool/guards.blood` |
| No private hostnames, CGNAT IPs, or personal `/home/<user>` paths in `blood/` and `scripts/` | `check_private_strings` in `blood/vein_tool/guards.blood` |
| Zero heap allocation on hot animation curves | `@budget(max_heap_allocs: 0)` test wrappers in `blood/vein_app/onboarding_tests.blood` |
| WCAG contrast floors across Vein's obsidian-crimson palette | `pkg/color` contrast test in `blood/vein_app/model_tests.blood` |
| Overlay lifecycle, rate-limiter, and Smart Preselect v2 invariants | `blood/vein_core/*_verify_tests.blood` (`pkg/verify` BFS models, mutation gates, and shrinking property tests) |
| Declarative rules over hardcoded pricing/filter hotfixes | `SmartRuleSet` (`smart_rules.json` / `ee2_parity.json`) + `blood/vein_core/smart_rules*.blood` + rule tests in `ee2_parity_tests.blood` & `filter_state_tests.blood` |
| Reproducible dependency resolution | Committed `blood/package.lock` (`blood pkg lock` / `blood pkg fetch`) |

## Honest Error Variants

Error types must name the real cause rather than collapsing distinct failures:

- `vein_trade.TradeError`: keep `CloudflareChallenge` (`403`),
  `RateLimited` (`429` with `Retry-After`), `SessionExpired` (`401`), and
  `Network` strictly separate.
- `vein_platform.PlatformError`: distinguish `UinputPermissionDenied`,
  `HyprlandUnavailable`, `ClipboardUnavailable`, and `Timeout`.

## Trust Boundaries

- External URLs & redirects: validate `https` scheme and allowed hosts on every
  external action; reject unexpected origins.
- Response bodies & config files: enforce hard byte caps
  (`std.sys.Fs.read_regular_bounded`) before decoding; write config/cookie files
  atomically with `0600` file / `0700` directory modes on Linux (`fs_private.c`).
- State machines: model the price-check lifecycle, onboarding stages
  (`OnboardingStage`), and pending delete/record states as explicit enums rather
  than parallel `bool`/`Option` flags.
- Threading: keep filesystem, HTTP/TLS, clipboard injection, and locale loading
  inside `worker.blood` (background channel); never block `view_*.blood` or
  `vein_fx.blood`.
- Testing: combine `pkg/verify` BFS/property tests, hermetic `std.sys.MemFs`
  guardrail tests, `@budget(max_heap_allocs: 0)` test wrappers, and headless GPU
  `--preview` screenshot inspection.

## Declarative Rules vs. Engine Boundary

- **Policy lives in JSON rules:** preselection thresholds, rune exclusion
  (`exclude_runes_from_pseudos`), Magic/Normal defence defaults
  (`disable_defence_on_magic_normal`), high-ilvl Magic rarity defaults
  (`magic_exact_rarity_ilvl_min`), aggregate pseudos (`pseudos`), and
  `count: 1` stat families (`count_groups`) belong in
  `blood/vein_app/data/smart_rules.json` and `ee2_parity.json` (mirrored by
  `SmartRuleSet.default_rules()` / `ee2_parity_rules()`).
- **Engine stays generic:** when a new case does not fit existing rule fields,
  extend `SmartRuleSet` (`smart_rules*.blood`), its JSON parser, and its
  generic evaluator with regression tests rather than hardcoding item-specific
  exceptions in `vein_overlay` or `vein_app`.
