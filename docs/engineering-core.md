# Engineering Core (`Strict` Profile)

`bargain_poe2` follows the **`Strict`** profile. Because its bottlenecks are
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
