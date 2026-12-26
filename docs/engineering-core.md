# Engineering Core (`Strict` Profile)

`vein` follows the **`Strict`** profile on Blood **`v0.0.23`** (run inside
`nix develop path:.`). Its primary external bottlenecks are GGG trade API rate
limits, Cloudflare, the Wayland compositor, and input injection, while local
hot paths (item parsing, rate-limit checks, numeric formatting, animation
curves, scroll math, palette lookups, and Blood-WASM rendering) are kept
strictly lean and zero-allocation where practical.

## Standing Rules

1. **Minimal visibility and earned symbols.** Default to `priv`, widen to `pub`
   only when another module or package genuinely consumes the symbol. Do not
   widen visibility to quiet lint warnings and avoid speculative abstractions or
   single-implementation interfaces without a test seam.
2. **No "what" comments.** Skip comments that restate code, section banners,
   commented-out code, and untracked `TODO`s. Keep inline comments short and
   focused on non-obvious *why* (OS quirks, protocol hazards, safety notes).
   Doc comments (`///`) state contracts on public items.
3. **Clear names and shallow control flow.** Queries name what they return;
   side-effecting functions carry verbs. Return early on refusals and model
   flows with explicit enums (`OverlayPhase`, `OnboardingStage`,
   `PendingDelete`, `HotkeyTarget`, `Screen`) instead of parallel
   `bool`/`Option` flags.
4. **Validate before compute; refuse before touch.** Check bounds, schemes,
   UTF-8 boundaries, and permissions before arithmetic or disk/state mutations.
   Propagate failures explicitly with `Result`/`Option`, `?`, `try`/`catch`, and
   `fails` (no blind panics or swallowed catches in production code). Keep
   `blood/blood-lint.json` at zero allowlist suppressions (`"allow": []`); fix
   root causes instead of silencing lints.
5. **Enforce rules in build config and CI.** Prefer the type system, compiler
   lints, static guards, `@budget` proofs, and invariant tests over prose
   reminders. Static gates must fail closed on missing data or parse errors.
6. **Document architectural measurements.** Record rationale and rejected
   alternatives for non-obvious architecture, dependency, or timing choices.
   Every PR answers: *What did you prove?*
7. **Rules first, engine second — no hardcoded workarounds.** Price-check,
   preselect, pseudo-stat, item-filter default, and `count: 1` stat-group
   policies belong in declarative `SmartRuleSet` rules
   (`blood/vein_app/data/smart_rules.json` and `ee2_parity.json`), not in
   ad-hoc `if`/`match` hotfixes inside overlay, preselect, or view code. When a
   needed behavior cannot be expressed with existing rule fields, extend the
   rule schema, JSON parser, and generic engine evaluator (with tests) so the
   behavior is configurable and reusable. Keep engine code strictly for general
   invariants (e.g. never overwriting `always_ignore` or pseudo-covered mods)
   and rule interpretation.

## Blood `v0.0.23` Performance & Memory Discipline

- **Zero-allocation hot paths.** Guard tight pure helpers with
  `@budget(max_heap_allocs: 0)` test wrappers (see
  `blood/vein_core/verify_tests.blood`, `blood/vein_overlay/budget_tests.blood`,
  and `blood/vein_app/onboarding_tests.blood`).
- **Avoid needless cloning.** Clear `clone_in_loop` and `needless_clone`
  strict lint findings using `[u8]` / `view str` / `get_view` borrows,
  `Bytes`, and `@derive(Copy)` on small value structs. Use O(1) circular/bounded
  eviction for rolling buffers (e.g. `telemetry.blood`).
- **Measure before optimizing further.** Use `blood profile` and `blood bench`
  inside `nix develop path:.` when investigating CPU or allocation regressions.
- **No floating-point drift on periodic FX.** Drive looping animations with
  integer modulo arithmetic rather than accumulating `f32` phase deltas.
- **C-shim hardening.** Every native C shim (`fs_private.c`, `unix_ipc.c`,
  `linux_native.c`, `linux_tray.c`, `win_native.c`, `win_hotkeys.c`) must use
  `O_CLOEXEC` / `pipe2`, retry `EINTR`, verify `lstat` / `S_ISDIR` before
  touching paths, `fsync` parent directories on atomic writes, free D-Bus
  errors (`sd_bus_error_free`), avoid returning stack pointers across
  timeouts, and handle large (>64 KiB) clipboard payloads safely.
- **WASM zero-import invariant.** Both `site/public/vein-web.wasm` and
  `site/public/vein-ui.wasm` must compile with zero WebAssembly host imports,
  enforced automatically by `site/wasm/build.sh`.
