## Summary

-

## What did you prove?

-

## Verification

Run inside `nix develop path:.` (Blood `v0.0.23` + `blood-ui` `wgpu-native v29.0.1.1`):

- [ ] `just ci` / `just blood-check` passes (incl. `vein_web_ui` and empty `blood/blood-lint.json` `allow`)
- [ ] `just blood-dead` passes (no newly introduced dead code)
- [ ] `just blood-test` passes (`pkg/verify` proofs, mock-HTTP tests, `@budget(max_heap_allocs: 0)` suites)
- [ ] `just blood-guards` passes (boundaries, lockfile rev parity, empty lint allowlist, UI event-loop guard, private-string scan, CI/justfile coverage)
- [ ] `just vein-app` builds (when `pkg/ui`, the native host, or `vein_app` changed)
- [ ] `just vein-chrome-sync` builds (when `vein_chrome_sync` or `unix_ipc.c` changed)
- [ ] `bash site/wasm/build.sh` and `cd site && npm run typecheck` pass (when `site/`, `vein_web_ui`, or `vendor/ui` changed)
- [ ] `nix build path:.#default` succeeds (when flake, packaging, or dependencies changed)
- [ ] Live Wayland (Hyprland) / Windows verification (when the HUD host or C shims changed)
