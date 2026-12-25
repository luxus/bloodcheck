# Engineering Core (`Strict` Profile)

`vein` follows the **`Strict`** profile. Because its bottlenecks are
external I/O (GGG trade API rate limits, Cloudflare, Wayland compositor, and
`/dev/uinput` input injection) rather than CPU, RSS, or binary size, `Exemplar`
benchmark diffs and allocation ceilings are intentionally omitted until a real
hot path emerges.

## Standing Rules

1. **Minimal visibility and earned symbols.** Default to private visibility,
   then `pub(crate)`, then `pub`. Do not widen visibility to quiet warnings and
   avoid speculative abstractions or single-implementation traits without a test
   seam.
2. **No "what" comments.** Skip comments that restate code, section banners,
   commented-out code, and untracked `TODO`s. Keep inline comments short and
   focused on non-obvious *why* (OS quirks, protocol hazards, `SAFETY` notes).
   Doc comments (`///`) state contracts on public items and `/// Worker body`
   helpers checked by automated guards.
3. **Clear names and shallow control flow.** Queries name what they return;
   side-effecting functions carry verbs. Return early on refusals and model
   flows with explicit enums instead of parallel `bool`/`Option` flags.
4. **Validate before compute; refuse before touch.** Check bounds, schemes, and
   permissions before arithmetic or disk/state mutations. Never use unproved
   `unwrap()`/`expect()` in production code. Every `#[allow(...)]` must be
   tightly scoped with `reason = "..."`.
5. **Enforce rules in build config and CI.** Prefer the type system, compiler
   lints, static guards, and invariant tests over prose reminders. Static gates
   must fail closed on missing data or parse errors.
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
