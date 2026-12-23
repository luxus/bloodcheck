# Blood Rewrite Ledger and `pkg/ui` Platform Gaps

Live status of moving `bloodcheck` to pure Blood (`.blood`) and deleting
`crates/*` Rust. Re-audited against Blood **`dev` `28cf1fb0`** (2026-12-23).
Update this file whenever a file flips status or an upstream gap closes.

## Product scope decisions (2026-12-23)

- **Windows is in scope.** `pkg/ui/win` reports `UI_CAP_WIN_ALL`, supports
  `SurfaceMode.OverlayHud` / `FloatingPanel`, `set_window_level`, `set_panel_origin`,
  and `register_hotkey`; the Windows overlay can be cursor-anchored. Keep and port
  `bloodcheck-platform/src/windows/*` instead of deleting it.
- **Linux overlay no longer waits for layer-shell.** Ship it as a borderless
  transparent `SurfaceMode.OverlayHud` (or `FloatingPanel`) xdg-toplevel for now.
  Accepted consequences on Wayland: no absolute cursor anchoring, no click-through,
  no always-on-top guarantee (see “Accepted Linux limitations”).
- **Right click and horizontal scroll are not requirements.** The overlay may use
  left click, vertical scroll, and keyboard only.

## Pins and toolchain

- Blood packages are pinned to dev commit **`28cf1fb0a1b4e1d68d63a56fdfe5940a277268ca`**
  (`blood/*/package.blood` → `Dep { source: .Git { rev } }`).
  `.Blood` resolves to the compiler's declared version (`v0.0.19`) whose `pkg/http`
  still uses `std.url.UrlView`; the dev compiler names it `std.url.View`, so tag packages
  do not load. Bump the rev in all manifests, then `blood pkg update && blood pkg lock`.
- Installed compiler: `blood 0.0.19 (#2375dddc, store vintage #84dcf744)` (latest dev build).
- `blood/cc.sh` expands Blood's `@response-file` link invocations for wrapped compilers
  (Nix clang drops `crt*.o`/`-L` when it sees a bare `@file`). `just blood-test` wires it.

## Status legend

`done` ported and compiling · `wip` partially ported · `pending` not started ·
`blocked` needs an upstream Blood fix · `waived` accepted product limitation.

## Progress

| Crate (Rust LOC) | Blood target | Status | Ported |
|---|---|---|---|
| `bloodcheck-parser` (4443) | `bloodcheck_core` | parser logic mostly in Blood; Rust shell is FFI re-export + model helpers | model helpers `done` (`parser_ext.blood`), shell deleted with overlay |
| `bloodcheck-trade` (5541) | `blood/bloodcheck_trade` | `wip` — models/error/http/client/credentials/poe2scout done, 13 tests | ~58% |
| `bloodcheck-platform` (7762) | `blood/bloodcheck_platform` | `wip` — error/IPC/input/geometry/hotkey/compositor/settings/steam/log-tail done, 16 tests; Windows (`1752`) in scope | ~35% |
| `bloodcheck-overlay` (18214) | `blood/bloodcheck_overlay` + `bloodcheck_app` | `wip` — five-screen shell + `query_builder` + 10 tests; tray/economy/pixel parity pending | ~35% |
| `bloodcheck_core` | `blood/bloodcheck_core` | `done`; FFI staticlib and `c_abi.blood` deleted | — |
| `bloodcheck_tool`, `bloodcheck_chrome_sync`, `promo_video` | same | `done` | — |

**All Rust is removed**: `crates/`, `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`,
`clippy.toml`, `.cargo/`, the Rust CI jobs, and the old `build.rs`/FFI staticlib path no
longer exist. `blood/bloodcheck_app` is the new native entry point.

The shipped app is a five-screen native shell: Price, Search, Settings (General,
Shortcuts, Chat, Regex, Account), Guide, and Themes, over the clipboard → parse → query →
`trade2` fetch pipeline, with refresh/copy/close hotkeys and persisted settings. Still
pending: pixel parity for the old popup header/footer, tray, economy graphs, and the
updater.

## New since the last audit

- `bloodcheck_core/parser_ext.blood`: `scale_to_quality_20`, `ArmourStats.*_q20`,
  `WeaponStats.{physical,elemental,chaos,total}_dps{,_q20}`, `ItemCat.trade_category_id`,
  `ParsedItem.is_modifiable`, `IMPLICIT_CANNOT_LOAD_AMMO_ID` — the Rust model helpers the
  overlay needs.
- `blood/bloodcheck_overlay` package (`bloodcheck_core` + `bloodcheck_trade` deps).
- `blood/bloodcheck_platform` package: `error.blood`, `ipc_types.blood`,
  `input_types.blood`, `geometry.blood`, `hotkey_types.blood`, `compositor.blood`,
  `settings.blood` (full `AppSettings`, sanitizers, private atomic store), `steam.blood`,
  `log_tail.blood`, `fs_native.blood` + `fs_private.c`, `platform_tests.blood` (16/16).
- `bloodcheck_overlay/query_builder.blood` + `query_builder_tests.blood` (6/6 passing):
  full conversion of `crates/bloodcheck-overlay/src/query_builder.rs` — rarity/corruption
  mapping, quality-normalized gear filters, count/and/not stat groups, crossbow
  cannot-load-ammo exclusion, waystone filters, seller-collapse/indexed-age filters.

## `bloodcheck_trade` → `blood/bloodcheck_trade`

New package: `caps: [.Clock, .Fs, .Net, .Process, .Random, .Scheduler]`,
`Dep { bloodcheck_core }`, FFI `bloodcheck_trade_fs_{mkdir,read,write_atomic}_private`
(`fs_private.c`; consolidate into a shared shim package later).

| Rust file | Lines | Blood file | Status |
|---|---:|---|---|
| `src/error.rs` | 114 | `error.blood` | `done` |
| `src/models.rs` | 926 | `models.blood` + `models_tests.blood` | `done` |
| `src/blood_http.rs` | 353 | `http.blood` | `done` |
| `src/rate_limit.rs` | 330 | reuse `bloodcheck_core/rate_limit.blood` | `done` |
| `src/client.rs` | 565 | `client.blood` | `done` for all public method paths; mock-server tests `pending` |
| `src/credentials.rs` | 742 | `credentials.blood` | `done`; store I/O tests `pending` |
| `src/poe2scout.rs` | 119 | `poe2scout.blood` | `done`; network test `pending` |
| `src/lib.rs` | 50 | namespace re-exports | `done` |
| `src/economy.rs` | 1158 | `economy.blood` | `pending` |
| `src/icons.rs` | 240 | `icons.blood` | `pending` |
| `src/updater.rs` | 620 | `updater.blood` | `pending` (needs SHA-256 + process/fs shims) |
| `tests/trade_client.rs` | 305 | `client_integration_tests.blood` | `pending` (needs a fake `http.Client` layer) |

## `bloodcheck-platform` → `blood/bloodcheck_platform`

| Group | Rust files (lines) | Plan |
|---|---|---|
| Done | `error` 83, `ipc_types` 66, `geometry` 344, `input_types` 249, `hotkey_types` 602, `linux/compositor` 70, `settings` 854, `steam` 216, `log_tail` 206, `platform_fs` 119 | ported to `blood/bloodcheck_platform` + 16 tests; `HotkeyConfig.from_settings`, private atomic store (`fs_private.c`), VDF/path discovery, bounded rotation-aware tailer |
| Next | `traits` 93, `clipboard` 242, `linux/{hyprland,ipc,hotkeys,process,uinput,x11_clipboard}` 2763, `windows/*` 1752 | `traits`/`FocusContext` with clipboard; then Unix socket C shims, `evdev`/`uinput`, X11/portal clipboard; then Win32 `SendInput`/hotkeys/pipe/registry |
| Linux native | `clipboard` 242, `linux/compositor` 70, `linux/hyprland` 937, `linux/ipc` 273, `linux/hotkeys` 383, `linux/process` 442, `linux/uinput` 396, `linux/x11_clipboard` 332 | `extern service` C shims: Unix sockets, `/dev/uinput` + `evdev`, X11 selection |
| Windows native | `windows/*` 1752 | **port, do not delete**: `SendInput`, `WH_KEYBOARD_LL` hotkeys, Win32 focus/DPI, Named Pipe, registry native-host registration |

Shared native shims (`fs_private`, Unix sockets) should move to one
`bloodcheck_native` package before the third copy appears.

## `bloodcheck-overlay` → `blood/bloodcheck_overlay`

| Group | Files | Status |
|---|---|---|
| Pure logic | `query_builder` 558 | `done` (+ 6 tests), now exposes `build_search_request_preselect` driven by `bloodcheck_core.build_preselect_plan_full` |
| Shell screens | `price`, `search`, `settings` (5 tabs), `guide`, `themes` | `done` in `bloodcheck_app` (`screens.blood`, `model.blood`, + 4 tests) |
| Pure logic | `state` 1497, `filter_state` 1423, `item_search` 850, `macros` 308, `theme` 239, `themes` 356, `themes_data` 808, `icons` 108, `demo_fixtures` 353 | `pending` |
| IO/orchestration | `native_host` 593, `main` 601, `platform_bridge` 746, `worker` 1380, `economy_worker` 404, `macro_worker` 276, `updater_worker` 165, `icon_cache` 507, `tray` 133 | `pending` (needs trade/platform) |
| Views | `popup_view` 1497, `popup_header` 944, `popup_footer` 78, `settings_view` 1142, `settings_tabs` 434, `settings_shell` 405, `onboarding_view` 628, `theme_selector` 451, `preview` 775 | `pending` — unblocked for Linux/Windows by the scope decision, still a large rewrite |
| App shell | `cli` 555 | `pending` |

The window entry is viable today:
`ui.Window.open(w, h, title, theme, ui.SurfaceMode.OverlayHud { start_hidden: false })`,
then `ui.Scene.new` + `Window.run_with`. `OverlayHud` is transparent, borderless,
non-key, and status-level. On Windows `set_panel_origin` + `register_hotkey` work;
on Wayland they return `0` (waived).

## Accepted Linux limitations (do not block the port)

These were previously listed as blockers; they are now product waivers:

1. **No `zwlr_layer_shell_v1`.** `wayland_linux.c` binds `xdg-shell`/`xdg-decoration`
   only; `blood_ui_set_window_level` (`shell_linux.c:1861`) and
   `blood_ui_set_panel_origin` (`:2109`) return `0` on Wayland. Consequence: the popup
   opens as a normal transparent toplevel; the compositor places it. Users can bind a
   Hyprland rule (`float`, `pin`, `nofocus`) or accept centered placement.
2. **No click-through.** `blood_ui_set_overlay_hits` (`:1917`) returns `1` but never
   calls `wl_surface_set_input_region`. The popup takes input wherever it is drawn.
3. **No cursor anchoring on Wayland.** Use `Window.display_at_pointer` only for
   relative placement; absolute `set_panel_origin` is X11/Windows-only.
4. **Right click / horizontal scroll absent.** Wayland forwards only `BTN_LEFT`
   (`wayland_linux.c:526`) and vertical scroll (`:535`). Waived by product scope.
5. **X11 cursor shapes** (`:2396`) still return `0`; Wayland is implemented.
6. **Glass/frost and icon atlas absent on Linux** (`:2078`, `:972`). Optional polish:
   apps can upload RGBA via `blood_ui_image`.
7. **A11y/IME**: IME is Wayland-only; AT-SPI2 is compiled off
   (`UI_LINUX_A11Y_ENABLED 0`). GTK-level a11y is not required for a price popup.

## Remaining real blockers

### Blocker B — resolved

The Rust staticlib bridge and `c_abi.blood` were deleted. `bloodcheck_app.main` is now the
Blood program root, so `std.sys.Host` and the HTTP client layers are wired legally:
`provide { std.sys.Host, ui.WindowHost, http.DnsLookup, http.ClientFetch(cfg) }`.
The whole workspace checks clean on the dev compiler.

### Blocker A — Linux integration gaps that still cost features

- **Event-loop FD pump** (`blood_ui_watch_fd`/`rearm`/`unwatch` stubs at `:2222`/`:2536`)
  blocks clean Hyprland-IPC/trigger-socket/`evdev` wakeups; use a polling worker until
  `CAP_EXTERNAL_PUMP` lands.
- **Global hotkeys** (`blood_ui_register_hotkey` `:2074` returns `0` on Linux): Windows
  registers `F5`/`F6` through `Window.register_hotkey`; Linux uses the same chords while
  the HUD is focused. Porting `evdev` is the next step for true Linux globals.
- **Tray** (`pkg/ui/desktop` links `desktop_stub.c` on Linux; no StatusNotifierItem).
  The app ships without a tray.

## Sequencing

1. **P1 (trade + platform polish):** economy/icons/updater ports, mock-`http.Client`
   integration tests, then Linux sockets/`evdev`/`uinput`/clipboard and Windows
   `SendInput`/hotkeys/pipe.
2. **P2 (experimental desktop host):** cursor-anchored placement via `set_panel_origin`
   on Windows/X11, Linux global hotkeys.
3. **P3 (overlay logic):** `state`, `filter_state`, `item_search`, `macros`, themes +
   `pkg/verify` models.
4. **P4 (overlay views):** settings, item search, economy graphs, onboarding, tray.
5. **P5 (upstream):** swap the vendored `pkg/ui` back to a fetched package once the
   external-FFI include policy / compiler pin allows it; add layer-shell, click-through,
   FD pump, glass, icons, and AT-SPI.
