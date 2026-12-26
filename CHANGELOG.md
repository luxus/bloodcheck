# Changelog

All notable changes to `vein` will be documented in this file.

## [Unreleased]

### Added

- **EE2-Style Widget Hub (`Shift+Space` / `F7` / `Tools`):** Added `view_widgets.blood` and `widgets_state.blood` with 6 tabs:
  - **Stopwatch / Split Timer:** Pure `vein_core/stopwatch.blood` FSM with Start/Pause/Split/Reset, optional global hotkeys (`HOTKEY_ID_STOPWATCH_TOGGLE` / `RESET`), `Client.txt` zone-change auto-split, last/avg split stats, and cap-24 split history.
  - **Stash & Vendor Regex Bar + PoE 2 Builder:** 15 PoE 2 presets (`waystone`, `tablet`, `gear`, `vendor`, `currency`), saved regex hotkey buttons (1-click Copy & Auto-Paste via `Effect.InjectPaste`), and interactive builder (category tabs, include/exclude chips, numeric min filters, 250-byte UTF-8-safe cap, Save to Hotkeys).
  - **Cheat Sheets & Pinned Images:** 5 structured PoE 2 sheets (`crafting`, `sekhemas`, `chaos`, `atlas`, `regex`) plus up to 8 pinned local PNG/WebP images (`Effect.LoadCheatSheetImage`, `O_NOFOLLOW`, 8 MiB / 4M px caps).
  - **Overlay Scratchpad (`NotesStore`):** Private atomic `notes.txt` (`0600`/`0700`, 32 KiB cap) with ~1s debounced save and Save Now button.
  - **Price-Check History & XP/Level Penalty:** 1-click reopen from `model.check_history` (zero extra API calls), plus live `vein_core.compute_xp_penalty` safe-zone pill in `view_telemetry.blood` and optional `char_level_override`.

### Changed

- **Unified Guide / Awakening FX:** Extracted shared `draw_splash_aura_at`, `draw_splash_drips_at`, `draw_volcanic_ash_flakes`, `splash_slow_breath`, and `logo_v_pulse_alpha` in `vein_fx.blood` so the Awakening ritual uses the exact same animation system and `brand:vein_glow` inner V-fissure pulse as the startup splash HUD; removed the legacy diagonal triangle shimmer (`draw_logo_shimmer_sheen`) and jagged progress diamonds.

### Fixed

- **PoE 2 Account Filtering & OAuth 2.1 Path:** Changed `OnlineFilterSummary.realm` default from `"poe2"` to `""`; added strict `is_poe2_realm` filtering in `fetch_poe2_characters_detailed` and `fetch_account_filters_detailed` so PoE 1 characters/filters are never shown under PoE 2; wired official OAuth 2.1 `GET api.pathofexile.com/character/poe2` support and surfaced `POE2_OAUTH_DOCS_HINT` when using `POESESSID` alone.

## [0.8.1] - 2026-12-26

### Added

- **Hermetic `vein_trade` Mock-HTTP Tests & Zero-Alloc Budgets:** Added `blood/vein_trade/mock_http_tests.blood` (`401`/`403`/`429`/`auto_retry_429`/`302`/transport/economy-cache tests via `http.Client.Stub` + `Clock.Test` + `MemFs`), `blood/vein_overlay/budget_tests.blood`, and expanded `@budget(max_heap_allocs: 0)` wrappers in `vein_core/verify_tests.blood` and `vein_app/onboarding_tests.blood`.
- **Zero-Suppression Lint Policy & Hardened Guardrails:** Cleared `blood/blood-lint.json` to `"allow": []` (plus `"affine"` for the 4 platform handle structs), added `vein_web_ui` to `blood lint` in `justfile` and `ci.yml`, added `just blood-dead`, compiled private-string regexes once in `vein_tool/guards.blood`, and added 5 new guards (lockfile rev parity, lint allowlist guard, expanded UI event-loop guard incl. `widgets`/`palette`/`scroll_follow` & FFI/net needles, expanded private-string scan, and CI/justfile lint coverage).

### Changed

- **Upstream `blood-nix` & `pkg/ui` Sync:** Updated `flake.nix`/`flake.lock` to `grisetio/blood-nix` `40f6e6e`; backported 20 `v0.0.23`-compatible `anomalyco/blood` fixes (`f3fc22cb..50ed22310`) into `blood/vendor/{ui,abi}` (incl. `1/64 pt` `size_milli` quantization, 64-line wrap cap removal on Linux & Windows, `field_edit` in-place append, Linux Insert/keypad mapping, WGSL shadow interior masking, deferred `Cmds.focus`, and GPU/overscroll guards); synced `site/src/ui-web/render.js`, `vendor/ui/web/js/render.js`, and smoke tests to `sizeMilli / 64`; rebuilt zero-import `vein-web.wasm` and `vein-ui.wasm`.
- **Blood `0.0.23` Speed & Memory Optimizations:** Zero-alloc paths for `waystone`, `parse_first_u32_any`, `rate_limit` prune/wait, `stat_id_suffix_view`, and O(1) circular eviction in `telemetry.blood`; `[u8]` byte scans, `Bytes`/`Vec.with_capacity`, `get_view`, and `@derive(Copy)`/`@inline` across `vein_core`, `vein_trade`, `vein_overlay`, `vein_platform`, `vein_app`, and `promo_video`; removed 18 dead legacy FFI functions from `vein_core`; wired `search_cache` into `window_ops`/`model_settings`.
- **Documentation & `AGENTS.md` Overhaul:** Refreshed all Markdown docs for `v0.8.1`, Blood `v0.0.23`, `blood-nix` `40f6e6e`, accurate `button-logic.md`, Blood-native `engineering-core.md`, and the `v0.0.24` upstream sync checklist in `docs/blood-ui-gaps.md`.

### Fixed

- **Security, C-Shim & Platform Safety:** Hardened `vein_trade/fs_private.c`, `vein_platform/fs_private.c`, `vein_chrome_sync/unix_ipc.c`, `linux_native.c`, `linux_tray.c` (`sd_bus_error_free` leak fix, `pipe2`), `win_native.c` (pipe timeout stack-UAF fix after `CancelIoEx`, `>64 KiB` clipboard truncation fix), and `win_hotkeys.c` (`WaitForSingleObject` timeout guard); checked HTTP status/CF headers before `resp.text()?`; tightened `credentials.has_forbidden_ctl` and `days_from_civil`; serialized MV3 `syncNow` in `extensions/chrome-sync/background.js`.
- **UTF-8, Parser, FX & Web Fixes:** Fixed UTF-8 slice-boundary traps in `diagnostics.blood` and `format_relative_age`, UTF-8-safe truncation in `settings.blood`, merged `Quality:` + `Item Level:` section parsing without `--------` in `vein_core/item.blood`, `economy_rev` cache invalidation in `vein_web_ui`, integer-mod periodic FX (eliminating `f32` drift), `site/wasm/build.sh` running checks inside `nix develop`, and `site/src/{wasm,fx-canvas,playground,worker}.ts` hardening.

## [0.8.0] - 2026-12-26

### Added

- **Gamepad / Controller Support (Linux `evdev` + Windows `XInput`):** Pure `GamepadRepeatState` FSM (`gamepad_types.blood`), passive Linux `evdev` discovery (works on Hyprland and Steam Deck without `!Hyprland` gating), dynamic Windows `xinput1_4.dll` → `xinput9_1_0.dll` polling, semantic UI actions (`A`/`B`/`X`/`Y`/`LB`/`RB`/`LT`/`RT`/D-pad/sticks/`Start`), contextual glyph hints when connected, and configurable PoE 2 controller-mode trigger chord (`Back + RB`, `Ctrl+Alt+C` → `Ctrl+C` fallback).
- **Sidekick Parity Shortcuts & QoL:**
  - **`Ctrl+MWheel` stash tab navigation** (Linux `evdev`+`uinput`, Windows `WH_MOUSE_LL`+`SendInput` with zoom suppression, configurable enable/reverse toggles).
  - **`Ctrl+Alt+F` hovered item stash/passive-tree finder** (`find_term.blood`, restores previous clipboard, passthrough on empty hover).
  - **Direct hover-to-open hotkeys** for Wiki/poe2db and Craft of Exile.
  - **Waystone Regex Pass/Fail Badge** (`waystone_check.blood`), **Compact Listings toggle**, **opt-in Right-Click Mod Exclude** (`right_click_exclude_mod = false`), and **In-App Diagnostic Log Viewer** (cap 80, redacted secrets).
- **PoE 2 `Client.txt` Telemetry HUD & Whisper Mini-HUD:** Fixed PoE 2 zone detection (`Generating level`, `Client-Safe Instance ID`, `[LOADING SCREEN]`, 10-locale trade whispers), added pure `vein_core/telemetry.blood` FSM with `pkg/verify` invariants (Campaign/Leveling pace, Waystone session runs/hr & deaths, Session earnings/div-per-hr, Trial of the Sekhemas/Chaos tracker, Boss/Pinnacle breakdown, zone-entry reminders), live-PID `Client.txt` discovery, auto-reloading tailer, floating Whisper Quick-Action Mini-HUD (newest-first cap 16, 5 templates incl. `Thanks`/`Busy`, `.InjectChat`), and `view_telemetry.blood`.
- **Account Characters, Online Filters & Wealth Tracker Foundation:** Added `vein_trade/account_auth.blood` (live PoE 2 character/level & online item-filter fetching via existing `POESESSID`, plus `OAuthPkce` foundation ready for GGG's OAuth 2.1 app), `vein_trade/wealth.blood` (bounded atomic JSON snapshots, `ManualSnapshot` live valuation, honest PoE 2 Stash API pending status), and `Screen.Wealth` (`F4`, `view_wealth.blood`).
- **24-Bucket `poe2scout` History Renderer:** Wired `fetch_item_history` through `worker_bg.blood` into popup sparkline + volume bars (falls back cleanly to `entry.sparkline`).
- **Anonymous Web Item Reporter & Cloudflare `workerd#7042` Fix (`vein.luxus.ai`):** Added `POST /api/report` + `GET /api/report/status` (`web-report` label, Origin/honeypot/PoE-2/rate-limit/dedupe guards) with `Submit Anonymously` UI and `cloudflare:sockets` TLS fallback when Cloudflare's edge returns HTTP `525` against `api.github.com`.

### Changed

- **Performance & Modularity Overhaul:** Stopped permanent 60 FPS idle popup redraws; split `worker.blood` into interactive `worker.blood`, background `worker_bg.blood`, and `watcher_loop.blood`; eliminated double startup DB loading; wired `MarketAnalysisCache` & `SearchIndexCache`; unified & split `vein_core/item.blood` (1428 → 104–331 lines/file), `vein_overlay/filter_state.blood` (1401 → 5 modules), and extracted `vein_trade/{crypto,url,cache}.blood`.
- **Vendored `pkg/ui` Cherry-Picks (`v0.0.24`):** Backported right/middle-click delivery in `v.on_input` (`5e1ab940b`), Wayland clipboard >50ms polling (`a70fa8c62`), `wgpuInstanceEnumerateAdapters` guard keeping `Vulkan | GL` (`a6cfff92a`), and dynamic image instance buffer growth >1024 (`a79a023c6`). Updated `docs/blood-ui-gaps.md` with checkpoint `c4ef158a0` and `Surface.invalidate`.

### Fixed

- **Security & Correctness (`P0`/`P1`):** Stripped credentials on cross-origin/scheme HTTP redirects; fixed `rate_limit` policy alias matching & `Retry-After` cap/overflow (`60s`); switched updater SHA-256 to streaming 64-byte blocks with `TradeError.IntegrityFailed` & fail-closed Ed25519 checks; fixed `fs_private.c` atomic temp race; fixed inverted `req_lvl` filter, single-bound `step_bound`, IEEE-754 `suggest_max_bound`, `mod_merge` conflicts, `market_analysis` NaN guards, `format_compact_count`, onboarding `delay_500`, `web_ui` `last_custom_raw`, and Linux Chrome manifest JSON escaping.
- **Keyboard & Modal UX:** Fixed global `Enter`/`Space` hijacking focused buttons, delete-confirm modal, and onboarding inner controls; `Escape` now blurs active text fields before dismissing; added `focus_for` rings; skipped hidden mods in popup nav; synced `min_match_count` on keyboard confirm/exclude; clamped Economy Search cursor to 60 rows; added Settings scroll & dropdown keyboard navigation.
- **Packaging:** Fixed `packaging/build-flatpak.sh` to build `.flatpak` bundles offline without requiring `org.freedesktop.Platform//24.08` installed on CI runners.

## [0.7.1] - 2026-12-25

### Added

- **Dynamic Fontconfig Multi-Font Fallback (Linux):** Replaced the single static fallback face in `blood/vendor/ui/linux/{text_linux.c,wgpu_linux.c}` with a 16-slot dynamic Fontconfig fallback chain (`FC_CHARSET` + `FC_COLOR = FcFalse`) so CJK, Thai, and rare symbols render and measure cleanly without `NOGLYPH` boxes.
- **24h Background `StatsCacheStore` Auto-Refresh:** `vein_app`'s background worker now refreshes live GGG `/api/trade2/data/stats` into `~/.cache/vein/trade2_stats.json` alongside economy sync and hot-reloads the in-memory `StatDatabase` when stale.
- **Automated Game-Data Audit Workflow & `just audit-data`:** Added `.github/workflows/sync-game-data.yml` (weekly + `workflow_dispatch`) to sync live GGG/EE2 data, run full `blood check`/`blood lint`/Corpus Audit tests/guards, open or update a PR when clean, or open/comment a deduplicated GitHub Issue on schema drift. Strengthened the `trade2_stats.json` corpus audit in `parser_tests.blood` with strict `skill.*` `Level #` and trailing qualifier checks.
- **Full 1:1 Web Stats DB & Interactive `"Something wrong?"` Issue Reporter (`vein.luxus.ai`):** Shipped the full `trade2_stats.json` + `stat_aliases.json` + `lower_better_stats.json` to `site/public/data/`, added `vein_ui_load_stats_db` and `vein_ui_read_active_report` to `vein-ui.wasm`, and added an interactive `"Something wrong?"` panel with a 2nd clickable item card (mark expected Select/Skip/Hide/Show/Match/Ignore per mod + categories + comment) that opens a prefilled GitHub issue draft or copies Markdown.
- **Full-Catalog Web Economy Search & 3-Day Cron Refresh:** Added `site/scripts/refresh-economy.mjs`, `site/public/economy-snapshot.json` (1,165+ live entries), dynamic icon slot binding (`16..=63`), search auto-focus, and `.github/workflows/refresh-economy.yml`.
- **Flatpak Packaging & Paste Auto-Select:** Added `packaging/build-flatpak.sh` / `ai.luxus.vein.{desktop,metainfo.xml,yml}` and auto-select on `Paste Item`.

### Fixed

- **Structural `Grants Skill:` & 4-Line Unique Mod Parsing:** Added first-class `ModOrigin.Skill`, `ItemFlags.unmodifiable`, `ParsedItem.{charm_slots,granted_skills}`, 10-language labels (`Grants Skill:`, `Charm Slots:`, `Radius:`, `Limited to:`, `Number of Trials:`, `Monster Rarity:`, `Monster Effectiveness:`, `Unmodifiable`), standalone `Grants Skill:` section parsing (intrinsic levelless class skills like `Parry`, `Raise Shield`, and `Spear Throw` map cleanly to `granted_skills` with zero hardcoded skill lists), 4-line multi-line mod joining (`[4, 3, 2]`), and refreshed `trade2_stats.json` to 9,632 live entries.

## [0.7.0] - 2026-12-25

### Added

- **True 1:1 `pkg/ui/web` Blood-WASM Overlay (`vein.luxus.ai`):** Vendored Blood `v0.0.23`'s official zero-import `ui.web.Surface<Msg>` adapter (`blood/vendor/ui/web/`) and built `blood/vein_web_ui` → `vein-ui.wasm` (zero Wasm imports, automatic WebGPU with Canvas 2D fallback), mounting Vein's **exact desktop `vein_app` UI** 1:1 in the browser with preset switching, screen tabs (`Price Check`, `Economy Search`, `Settings`, `Guide`), and live PoE 2 `Ctrl+C` item pasting.
- **Multi-Loot-Filter Discovery & Picker:** Preserved all discovered `*.filter` files (`detected_loot_filters`) and rendered clickable filter chips + `Off` in both Settings and Onboarding Guide instead of only keeping index 0.
- **4-Step Onboarding Guide (`StepBehavior`):** Added a dedicated step between League/Language and Shortcuts for configuring Search Trigger (`Delay (500ms)` / `Instant` / `Manual`), Rules Preset (`Vein Smart` / `EE2 Parity`), and optional Loot Filter selection.
- **Windows Installer (`Inno Setup 6`):** Added `packaging/vein.iss` and multi-resolution `packaging/vein.ico` (16–256 px) to produce `vein-<version>-windows-x86_64-setup.exe` with Start Menu & optional Desktop shortcuts, per-user UAC-free install to `%LOCALAPPDATA%\Programs\Vein`, clean separation of settings (`%APPDATA%\vein\`) and cache (`%LOCALAPPDATA%\vein\cache\`), optional autostart, clean uninstaller (preserving user data by default), silent in-app self-update compatibility, CI silent install/uninstall smoke testing, and updated website/README download entries.
- **Refreshed `v0.7.0` Screenshots:** Regenerated all screenshots in `docs/screenshots/` (`rare-item.png`, `unique-item.png`, `currency.png`, `item-search.png`, `settings.png`, `listing-preview.png`, `onboarding-behavior.png`) directly from the current binary.

### Changed

- **`Vein Smart` Default Rules Preset:** Switched `AppSettings.rules_preset` and `normalize_rules_preset` default from `"ee2"` to `"smart"` (`smart_rules.json`) so new installs get weighted scoring, Magic/Normal base auto-select, rune-free pseudos, and unique roll-percentile filtering out of the box (`EE2 Parity` remains selectable in Settings & Guide).

## [0.6.0] - 2026-12-25

### Added

- **Flexible `Match ≥ N of M` Rare Search (`count: N`):** Added a 1-click toggle in the Modifiers header cycling between `All (M)` and native GGG `trade2` `count: N` stat groups (`≥ (M-1)/M` down to `2/M` or `1/2`) while keeping `not` and multi-ID `count: 1` groups separate.
- **Market Confidence, Currency Normalization & Price-Fixer Detection:** Added pure `vein_overlay/market_analysis.blood` with declarative `MarketAnalysisRules` (`smart_rules.json` + `ee2_parity.json`), live `EconomySnapshot` conversion across `exalted`/`divine`/`chaos` and core currencies, `Solid`/`Moderate`/`Thin` confidence badges in the hero valuation well, clean mixed-currency estimates, and `Fixer?` outlier flagging for extreme/stale/repeat low bait listings.
- **Inline Roll-Quality Mini-Bars & `MAX` Badge:** Added `roll_percentile` (inverting `lower_is_better` mods) and compact `28×4pt` roll-quality bars color-coded by percentile (muted / neutral / emerald / gold) with a gold `MAX` badge at `≥ 99.5%`.
- **Smart `0–2` Listings Rescue (1-Click Relax):** Added `vein_overlay/smart_relax.blood` proposing up to 3 prioritized, least-lossy 1-click relaxations (`Use Any Ele/Res/Attr`, `Match ≥ (M-1)/M`, `±10%`/`±20% rolls`, `Any base`, `Any ilvl`, `Magic + Rare`) whenever a search returns `0–2` listings, applying and re-searching in one click.
- **Craft Potential Affix Counter & `Open Affix` Chip:** Added `vein_core.item_affix_summary` displaying live `2P/2S · 2 open` / `Full` status pills in the header plaque for Magic/Rare items plus a 1-click `Open Affix` filter chip toggling empty prefix/suffix pseudo rows.
- **Instant In-Memory Check History Strip:** Keeps the last 15 checked items (deduplicated by raw text) with cached `ActiveCheck` snapshots and typical price tags in a clickable `Recent` pill strip above the footer — switching back executes zero GGG API requests.
- **Blood-WASM Website (`https://vein.luxus.ai`):** Added `site/` with a pure zero-import Blood-WASM engine (`site/wasm/build.sh` → `vein-web.wasm`, 129 KB) and a Cloudflare Workers (`cf` + `cloudflare.config.ts`) obsidian-and-blood interactive showcase & PoE 2 parser playground.

### Changed

- **Declarative Rules Engine Overhaul (`SmartRuleSet` v2):** Added Standing Rule #7 (rules first, engine second — no hardcoded workarounds) across `AGENTS.md`, `docs/engineering-core.md`, and `docs/code-quality.md`; moved `exclude_runes_from_pseudos`, `disable_defence_on_magic_normal`, `disable_defence_on_unique`, `unique_min_roll_percentile`, `exclude_runes_from_q20`, `magic_exact_rarity_ilvl_min`, `magic_exact_rarity_max_tier`, `magic_base_match_base_type`, `market_analysis`, and 11 `count_groups` (`Any Ele` / `Any Attr` / `Any Res`) into `smart_rules.json` and `ee2_parity.json` with 1-to-1 parity tests.
- **Blood `v0.0.23` & `grisetio/blood-nix`:** Upgraded manifests, `blood/package.lock`, `vendor/ui`, `vendor/abi`, and GitHub Actions CI/Release workflows to official Blood `v0.0.23` (`f3fc22cb`), switched `flake.nix` to `github:grisetio/blood-nix` (`blood` + `blood-ui`), added `VEIN_WGPU_INCLUDE`/`VEIN_WGPU_LIB` support to `blood/scripts/ui-cc.sh`, and refreshed `docs/blood-ui-gaps.md`, `README.md`, and `AGENTS.md`.
- **Search `Left`/`Right` Key Precedence (`#4975`):** Attached focus-owned `View.on_key` bindings to `item_search_input` for empty-query `Left`/`Right` and `Alt+Left`/`Alt+Right` category switching under Blood `v0.0.23`.

### Fixed

- **PoE 2 `trade2/fetch` Parsing (`invalid JSON response`):** Handled structured PoE 2 mod objects, `clean_trade_mod_markup`, `fractured`/`desecrated`/`crafted` routing, `"extended": []`, and surfaced JSON decode details on error.
- **Full Listing Preview & Extra-Mod Diff:** Removed the 10-mod cap and 54-char clipping on listing previews, fixed bottom footer collision, and highlighted modifiers missing from the user's item with amber left bars and `+$N new` badges.
- **EE2/Sidekick Engine Parity Fixes:** Normalized inverted and negative roll ranges (`(75-25)`, `(-20--10)`), averaged multi-value mod ranges (`Adds # to #`), removed the bogus `value < 0` negative-better heuristic, merged duplicate/hybrid explicit rows sharing one `trade2` stat ID, fixed symmetric negative tolerance math, and added rune-stripped native Q20 calculations.

## [0.5.1] - 2026-12-25

### Added

- **Transparent Startup Splash HUD:** Replaced the plain desktop startup notification with a click-through `300×340` transparent splash (`OverlayHud`) featuring `vein-logo.png`, a pixel-exact red V-fissure heartbeat glow mask (`brand:vein_glow`), a breathing volcanic crimson aura, 5 viscous dripping blood streams with falling teardrops, and drifting embers (with desktop notification fallback when no overlay HUD is available).
- **Obsidian `vein-logo.png` Branding & Upgraded FX:** Wired `vein-logo.png` across the UI, upgraded Searching (glowing fissure seam, micro-drips, sparks), Refresh-burst (shockwave sparks + crimson droplets), Awakening onboarding (drips, embers, shimmering obsidian emblem), and onboarding progress animations, and added a hover-only crimson sheen plus a strictly downward varying-X blood drop beneath `Search [S]` and `Open in Browser [B]`.
- **14 Core Currency Icons:** Expanded startup core currency icons from 3 to 14 (including Regal Orb, Alchemy, Vaal, Annul, Artificer, Mirror, Transmute, Aug, Chance, GCP, and Bauble) with real-icon replacement for fallback orbs.
- **Magic Breach Tablet Safeguards & Data-Driven Tests:** Mapped `"toweraugment"` → `.Tablet`, added two-pass Magic base-type stripping (`ItemDatabase.find_magic_base`), skipped Tablet map-device helper lines, added HTTP 400 `item_type` retry when a category is set, and added real `items.ndjson` category audits plus Magic roundtrip property tests.

### Changed

- **Rebalanced Popup Header & Cleaner Chrome:** Restructured `header_plaque` so titles and subtitles stay single-line even at `560–620pt`, tucked smaller quiet `Wiki`/`db`/`CoE` links beneath `nav_switcher`, moved valuation/sparkline/volume into a dedicated full-width economy sub-strip, removed redundant footer shortcut hints, removed the redundant Item Search placeholder text, removed extra Settings sidebar spacers, and toned down `Search [S]` to a deeper blood-crimson.
- **Blood `dev` Sync (`08618a7c`):** Synced workspace manifests, `blood/package.lock`, `flake.nix`, and vendored `pkg/ui` + `pkg/abi` to `anomalyco/blood` `dev` (`08618a7c`), keeping Linux `WGPUInstanceExtras` Vulkan|GL and `BLOODCHECK_WGPU_LOG` defaults, and reorganized `docs/blood-ui-gaps.md`.

### Fixed

- **Chrome Native Messaging Host (`io.vein.sync`):** Auto-registered host manifests with resolved absolute binary paths across Linux and Windows targets.
- **Search Auto-Focus, Shortcuts & Detached URL Opener:** Auto-focused `item_search_input` on every path into `.Search` (setting `typing_field = true` before restep), fixed `Left`/`Right` category navigation, `B`/`S` popup/search shortcuts, and `cmd`/Ctrl hotkey capture, and switched Linux browser URL opening to a detached double-fork helper.
- **Magic Rarity Eligibility with Pseudo Mods:** Excluded `.Pseudo` rows from explicit affix slot counting in `allowed_non_unique_rarities` so 1-prefix 1-suffix Magic items with aggregate pseudos remain selectable as `Magic`.

## [0.5.0] - 2026-12-25

### Added

- **Signature Vein Bloody Obsidian-and-Crimson UI:** Focused Vein on a cohesive obsidian (`#0A0709`/`#110B0E`/`#171014`) and arterial crimson (`#D91E36`/`#FF3B52`) visual identity with forged-gold `T1`/Divine accents, emerald positive deltas, bone/rose-ash typography, rarity-tinted item header plaques with top hairline glints, Sidekick-style valuation pills with sparkline + `%` delta badges, crimson-trimmed `Typical` hero price wells with `floor · med · max` spread bars, amber freshness dots on recent listings, and waystone danger row tinting (47-theme selector paused while keeping `vein_overlay`'s theme catalog intact).
- **Arc-Style Awakening Onboarding & Organic Arterial FX:** Added an explicit `OnboardingStage` flow (`Awakening` -> `StepSession` -> `StepLeague` -> `StepShortcuts`) with a ~2.2s animated arterial splash (click/`Enter`/`Space`/`Esc` skip, bypassed under `reduced_motion`), a canvas-drawn blood-vessel progress bar, collapsible manual cURL fallback, league & language pickers, tactile keycap showcase, organic `lub-dub` cardiac pulse curves, and curved `quad_bezier` vessels with `pkg/motion` easing and subtle zero-alloc `pkg/noise` Perlin wobble.
- **10-Language PoE 2 Item Parsing & Price Checking:** Added `vein_core/locale.blood` and `locale_strings.blood` supporting `en`, `de`, `fr`, `es`, `pt`, `ru`, `ja`, `ko`, `th`, and `cmn-Hant` with automatic clipboard header detection (`detect_item_language`), explicit `game_language` override in Settings & Onboarding, lazy per-language compact locale DBs (`blood/vein_app/data/locales/`, 5.3 MB total), canonical English / GGG `trade2` stat ID normalization, and localized browser URL helpers.
- **`pkg/motion`, `pkg/color`, `pkg/fuzzy`, and `pkg/noise` Adoption:** Upgraded Economy Search ranking to Smith-Waterman fuzzy matching (`pkg/fuzzy`), added `pkg/color` WCAG contrast auditing (`>= 7:1` body, `>= 4.5:1` muted/accents), replaced hand-rolled cubic easing with `pkg/motion`, added deterministic `pkg/noise` arterial wobble, and added `@budget(max_heap_allocs: 0)` pulse-curve tests.
- **Blood-Native Guardrails & Dependency Budget:** Replaced legacy Rust/Cargo checks in `blood/vein_tool/guards.blood` and `dep_budget.blood` with pure-Blood checks for package dependency boundaries, single `anomalyco/blood.git` revision pinning, UI view/FX event-loop blocking-call bans, `.blood` file/folder limits, private strings, and `blood/package.lock` package/URL validation.
- **Packaging & Release Hygiene:** Bundled `data/locales/*.json` across `just install`, `flake.nix`, `packaging/build-appimage.sh`, and Linux/Windows GitHub Actions release staging.

### Changed

- **Module Splits & Docs Modernization:** Split `blood/vein_app/main.blood` (1,473 -> 957 lines, extracted `app_loop_ops.blood`) and `blood/vein_app/model.blood` (1,446 -> 956 lines, extracted `model_settings.blood`) well below the 1,500-line ceiling; rewrote `docs/code-quality.md` and updated `docs/blood-ui-gaps.md` for pure Blood `v0.5.0`.
- **Local `vendor/ui` Sync:** Ported upstream native fixes `033f14b0` (tall single-line field vertical centering) and `100ed29d` (Windows Alt chords, scancodes, `EV_TEXT` base key, and key-up events) into `blood/vendor/ui/`.
- **Cleared All Lint Advices:** Fixed `Palette` `large_copy_struct` and `ModFilterRow.from_parsed` / `NumericFilterField.new_numeric` `bool_param_flag` advices (zero lint findings across the entire workspace).

## [0.4.1] - 2026-12-24

### Fixed

- **Consuming Windows Hotkey Hook (`WH_KEYBOARD_LL`):** Replaced `RegisterHotKey` on Windows with a dedicated low-level keyboard hook (`blood/vein_platform/win_hotkeys.c`) so pressing `Ctrl+D` no longer leaks `D` (moving right) into Path of Exile 2, while never consuming modifier edges and keeping `RegisterHotKey` as fallback.
- **Quick `Ctrl+D` Reliability on Remote Connections:** Ignored only Vein's own tagged `SendInput` events (`VEIN_SENDINPUT_TAG`) instead of blanket-skipping `LLKHF_INJECTED` so RDP/Parsec/Sunshine/Moonlight/Steam Remote Play inputs still fire; added `wScan` via `MapVirtualKeyW`, `OpenClipboard` retry (`20 × 5ms`), split release-vs-avoid modifier selection (`RightCtrl` on `LeftCtrl` collision without redundant releases), `12ms`/`550ms` copy polling with a single `200ms` retry, and `16ms` UI loop wait while copying.
- **Overlay Keyboard Focus on Windows:** Switched Windows popup windows to `focus: .Activating`, added `vein_platform_win_focus_own_window` (`AttachThreadInput` + `SetForegroundWindow` + `SetFocus` with `SwitchToThisWindow` fallback) on reveal/screen transitions (skipping `NoItem` mini-toasts), and added `ui.Mods { cmd: true }` bindings alongside `ctrl: true` to match `shell_win.c`'s `VK_CONTROL` mapping.
- **Windows Chrome Native Messaging Host (`io.vein.sync`):** Normalized forward slashes to backslashes in HKCU registry values and manifest paths (preferring `APPDATA`), resolved sibling `vein-chrome-sync.exe` reliably (failing honestly if missing), auto-registered silently on Windows startup, resolved `APPDATA`/`LOCALAPPDATA` in `vein_chrome_sync`, and switched Windows `stdin`/`stdout` to `_O_BINARY` so 4-byte framing is not corrupted by CRLF translation.
- **Honest Chrome Sync vs. Manual Session Status:** Tracked credential `source` (`"chrome_sync"` vs. `"manual"`) and actual `chrome_host_registered` state so pasting a manual cURL command turns `Manual Session` green instead of falsely marking `Chrome Extension Sync` connected.

## [0.4.0] - 2026-12-24

### Added

- **Official Vein Release (`Vein — PoE 2 Price Checker written in Blood`):** Clean full rebrand across packages, binaries (`vein`, `vein-chrome-sync`), Chrome Native Messaging host (`io.vein.sync`), config/state/cache directories (`~/.config/vein`, `~/.local/state/vein`, `~/.cache/vein`, `%APPDATA%\vein`, `%LOCALAPPDATA%\vein\cache`), IPC (`vein.sock` / `\\.\pipe\vein_ipc`), Hyprland hooks, desktop entry, and GitHub repository (`luxus/vein`).
- **Crimson Abyss Theme & V-Fissure Icons:** Added the new obsidian-and-crimson `"vein"` default theme (48 built-in themes total), Abyss-fissure V app and Chrome extension icons (`packaging/vein.png`, `extensions/chrome-sync/icons/`), in-app vector emblem (`draw_vein_logo`), and procedural crimson-V system tray icons on Linux and Windows.
- **NixOS Binary Cache (Cachix):** Published prebuilt `x86_64-linux` Nix packages to `https://luxus.cachix.org` via GitHub Actions CI and Release workflows, with `luxus.cachix.org` configured in `flake.nix` and documented in `README.md`.

### Changed

- **Renamed `just` App Recipes:** Renamed `blood-app` → `vein-app` and `blood-chrome-sync` → `vein-chrome-sync`.

## [0.3.0] - 2026-12-24

### Added

- **Pure Blood Rewrite & Cross-Platform Native Overlay:** Completed the full rewrite into Blood (zero Rust/Cargo) using `pkg/ui`, with Linux Wayland (`zwlr_layer_shell_v1` transparent full-output overlay + click-outside dismiss + Hyprland IPC hotkeys + persistent `/dev/uinput` hover copy + SNI tray icon + native `org.freedesktop.Notifications` startup toast) and Windows D3D12/Win32 support (tray icon, tray balloon notifications, clipboard helpers, Named Pipe IPC).
- **100% Exiled Exchange 2 Parity Preset & Dual JSON Rules (`ee2_parity.json` / `smart_rules.json`):** Added version 2 declarative rulesets with a live `Rules preset` toggle in **Settings → General** switching between **EE2 Parity** (`ee2_pseudo` / auto-detected `ee2_exact`, capped `ilvl`, `corrupted: false` / `twice_corrupted: false`, `req_lvl` max bound, quality/socket/gem/trial/unidentified-tier thresholds, `pDPS`/`eDPS` share rules, `<= 3` visible Unique auto-enable, constant-roll & rune hiding with `Morior Invictus`/`Darkness Enthroned` exceptions, high-value anointment detection, 8-mod Waystone `# Modifiers` pseudo) and **Vein Smart** (weighted slot-specific scoring + Sidekick-inspired Magic/Normal base auto-select & `ilvl >= 82` rare base detection).
- **Overlay & Settings Polish:** Added compact 2-row Chat Commands and Regex Hotkeys cards with mod-style `Auto-send` / `Auto-paste` toggles, hover tooltips, trash icon + confirmation dialog; unified `Corrupted` active chip styling; clickable footer league jump focusing the League input; Craft of Exile PoE 2 beta URL (`https://beta.craftofexile.com/?game=poe2`); clear 1–2–3 Chrome Sync / Browser Bridge setup; and NixOS flake packaging + Linux `.desktop` / hicolor icon registration.
- **GitHub Releases for Linux & Windows:** Added `.github/workflows/release.yml` publishing `x86_64-unknown-linux-gnu.tar.gz`, `windows-x86_64.zip`, and `vein-chrome-sync.zip` with SHA-256 checksums.

### Fixed

- **Installed-Layout Data Resolution & Chrome Sync Host Manifest:** Updated `data_search_roots()` and `load_anointment_database()` to resolve exe-relative (`../share/vein/data`) and `XDG_DATA_DIRS` paths, and fixed `install_chrome_host_manifest()` to point at the sibling `vein-chrome-sync` binary with the pinned Chrome extension ID.

## [0.2.4] - 2026-12-23

### Changed

- **Blood `vein_core` Is Now the Sole Parser & Rate-Limit Engine (Linux-Only):** Ported the remaining PoE 2 parser pipeline (`item`, `stats`, `pseudo`, `preselect`, `anointments`, `client_txt`, `waystone`) to Blood in `blood/vein_core`, deleted ~2,900 lines of duplicated pure-Rust fallback code from `vein-parser` and `vein-trade`, and linked `libvein_core.a` directly by default (removing the opt-in `blood-engine` feature flag).
- **Linux-Only Releases & CI:** Archived the last Windows-supported state on branch `windows-legacy` (`4af659a`), dropped Windows CI/release jobs on `main`, and updated the Linux release workflow to build and link `libvein_core.a` directly plus publish `vein-chrome-sync.zip`.

## [0.2.3] - 2026-12-22

### Added

- **Blood Workspace, Formal Verification & Native Repo Tooling (`blood/`):** Added Blood `v0.0.19` workspace (`vein_tool`, `vein_core`, `vein_chrome_sync`, `promo_video`), retired the Python `scripts/*.py` helpers in favor of `blood/vein_tool` (`guards`, `dep-budget`, `sync-stats`), wired opt-in Linux `--features blood-engine` staticlib FFI in `vein-parser` and `vein-trade`, and added Blood checks/tests/guards/FFI/Chrome-sync builds to Linux GitHub Actions CI.
- **Exhaustive `pkg/verify` Proofs & Property Tests (`blood/vein_core/`):** Added BFS state-machine models, `verify.breaks` mutation gates, and shrinking property tests for `RateLimiter`, the `OverlayState` + worker concurrency lifecycle, and Smart Preselect v2.

### Fixed

- **Overlay Hold/Dismiss Concurrency & Focus Races (`vein-overlay`):** Unified UI and worker request sequence IDs behind a shared monotonic `AtomicU64` (`next_request_seq()`), bumped `request_seq` on `dismiss()`, scoped `CancelPendingSearch(seq)` so releasing Hold on a pinned popup no longer cancels its delayed auto-search, moved `handle.show()` inside the `request_seq` guard to stop stale copies from resurrecting or showing a hidden surface, and released `keys_active` when re-triggering or showing toasts.
- **Smart Preselect v2 Override Consistency (`vein-parser`):** Enforced `always_ignore` precedence over `always_include` on Waystones and applied `always_ignore` / `always_include` overrides consistently on Unique items in Smart mode.
- **Over-Capacity Sliding-Window Rate Limiter Wait (`vein-trade`):** Fixed `RateLimiter::wait_duration` to wait until the excess hits expire (`timestamps[len - max_hits]`) instead of only the oldest hit when a bucket exceeds `max_hits`.

## [0.2.2] - 2026-12-22

### Added

- **Settings Icon Rail, Custom Icons & Auto-Save (`settings_shell.rs`, `icons.rs`):** Collapsible `212pt ↔ 56pt` icon rail with tooltips, custom 16×16 SVG icons for tabs and sections, `Application` section (`Setup Guide` + `Close completely`), `PoE 2 Account` tab rename, immediate auto-save on blur/Enter/tab switch, and auto-dismissing bottom-right `ToastHost` notifications.
- **Economy Search Virtualization, Volume & Streamlined Layout (`item_search.rs`, `icon_cache.rs`):** Renamed `Item Search` → `Economy Search`, removed redundant header bar in favor of inline search input + cogwheel Settings button, virtualized full-list scrolling (`El::virtual_rows`) over all 1,153+ cached entries, pulsing `Skeleton` icon placeholders with a single persistent icon-fetch worker, `Item | Price | Volume | 7d Trend` columns (`poe.ninja` hourly volume & `poe2scout` listed count), clickable `Close`, and two-click footer actions (`Updated …` → `Click again to update`, active league → `Click again to change league`).
- **Hover Tooltips Across Overlay & Settings (#15):** Added Rune `.help(...)` tooltips across Price Checker controls, Economy Search, Setup Guide, and Settings.

### Fixed

- **Setup Guide Layout & Flow (`onboarding_view.rs`):** Fixed text wrapping and modal height fitting, replaced the 6-button Step 1 layout with clear `Chrome Sync (recommended)` and `Manual cURL` option cards + `PoE 2 Account →` link, kept the guide open on `Load Leagues` with an inline league picker, and clarified Step 3 default shortcuts with `Customize in Shortcuts →`.
- **`PoE 2 Account` Tab Freeze with Long `cf_clearance` (`settings_view.rs`):** Replaced eager single-line `secret_input` rendering for stored secrets with constant-length masked summaries (`••••••••••••`) + click-to-edit / `Replace` draft flow so 1,100+ character Cloudflare cookies no longer stall tab switching.
- **Windows Outside-Click Dismiss (`WH_MOUSE_LL`):** Dismissed overlay popups when clicking outside on Windows via on-demand mouse hook watcher.
- **Superior / Exceptional Base Prefixes & Split Elemental Damage (#16):** Normalized `Superior` / `Exceptional` prefixes and parsed split `Fire` / `Cold` / `Lightning Damage:` weapon lines in `vein-parser`.
- **Rust `1.100.1` Toolchain & Clippy:** Updated `rust-toolchain.toml` to `1.100.1` and resolved Linux/1.100 clippy lints.

## [0.2.1] - 2026-12-22

### Added

- **First-Run Setup Guide & Chrome Sync Links (`onboarding_view.rs`, #14):** Added an interactive **Setup Guide** modal popup with live step status badges (`POESESSID`, League, Shortcuts), a prominent close button, a `Setup Guide` reopen button in the Settings footer, Chrome Sync extension `.zip` download / setup guide / local folder buttons, and upgraded **Settings → Account** Chrome Sync controls.
- **Standalone Chrome Sync Release Artifact:** Added `vein-chrome-sync.zip` + `.sha256` sidecar to the Windows job in `.github/workflows/release.yml`.
- **Windows `--console` Debug Flag:** Added an opt-in `--console` flag on Windows for daemon logging while keeping normal release launches silent.

### Fixed

- **No Windows CMD Window on Launch (#10):** Enabled `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` (enforced by `check_windows_gui_subsystem` in `scripts/check_guards.py`), attached to the parent console for CLI subcommands, and kept double-click launches silent.
- **Windows Economy & Stats Cache Paths (#11):** Resolved Windows cache directories via `LOCALAPPDATA` → `APPDATA` → `USERPROFILE\.cache` instead of requiring `XDG_CACHE_HOME`/`HOME`.
- **Windows Chrome Native Messaging Discovery (#12):** Auto-registered the `io.vein.sync` native messaging manifest directly via Win32 `HKCU` Registry APIs (Chrome/Chromium/Edge/Brave/Vivaldi, zero `reg.exe` flash), stripped `\\?\` verbatim path prefixes, preserved existing `allowed_origins`, and accepted `--parent-window=<hwnd>` before `chrome-extension://.../`.
- **Hold `Ctrl+D` Flickering & Stuck Modifiers (#13):** Suppressed OS key-repeat events across bindings via `held_keys` and `WindowsHookTracker`, never consuming modifier presses/releases.
- **Quick Item Search (`Ctrl+Space`) Typing & Layout:** Fixed Windows text input focus with `rune_kit::TextInput` + `.preserve_focus_on_press(true)` + `tx.focus(...)`, widened the popup to `700×580` so full item names fit, replaced price text with aligned currency orb icons (prefetching common currency icons first), hid the `Trade` button for non-unique items (bought via Ange's exchange), and moved the active league into the footer to match the Price Checker popup.

## [0.2.0] - 2026-12-22

### Added

- **Native Windows Support (`vein-platform/src/windows/`, `vein-overlay/src/platform_bridge.rs`):** Win32 `SendInput` copy/paste/chat injector with held-modifier hygiene, dedicated `WH_KEYBOARD_LL` global hotkey hook (PoE 2 focus-gated, key consumption, hold-to-peek release, live reload), `GetForegroundWindow` + UIPI Administrator detection, per-monitor DPI-aware cursor placement, local Named Pipe IPC (`\\.\pipe\vein_ipc`), Windows Steam/standalone `Client.txt` discovery, Windows Chrome/Edge/Brave Native Messaging registration, and `.exe` self-update detection.
- **Windows CI & Release Packaging:** Added `windows-check` job (`clippy -D warnings` + `cargo test`) in `.github/workflows/ci.yml` and `windows-x86_64` release build producing `vein-v0.2.0-windows-x86_64.exe` and portable `.zip` (with Chrome sync extension) + `.sha256` sidecars in `.github/workflows/release.yml`.
- **Smart Preselect v2 (`vein-parser`):** Tier-aware modifier scoring (`T1`/`T2` prioritized, `T4+` penalized), practical pseudo-stat auto-select thresholds (e.g. Ele Res `>= 45%`, Life `>= 60`, Mana `>= 70`, Chaos Res `>= 15%`, MS `>= 20%`), fractured Amulet/base focus, Waystone explicit skip, expanded caster/quiver/jewel priorities, `max_picks = 3`, and `NegativeRoll` / lower-is-better `max` bound filling.
- **Item Search, Icons, Themes & Extended Price-Check Controls:** Quick Item Search (`Ctrl+Space`), lazy cached `web.poecdn.com` / `assets.poe.ninja` WebP/PNG icons, 47 OpenCode color themes with searchable keyboard selector, Q20 normalization, unique delta rolls, waystone danger badges, anointment oil costs, duplicate stat-ID `count(min: 1)` groups, min-max `AR`/`EV`/`ES`/`ilvl`/`Req` ranges, rarity chips, dynamic browser URL sync, tabbed Settings with chat commands & regex hotkeys, and GitHub release auto-updater.

### Fixed

- **Parser & Popup Polish:** Parsed catalyst `Quality (...)` and Jewel/Charm/Flask header properties, skipped jewellery implicits and rare `ilvl` in Smart mode, fixed rare header height bloat, expanded popup upward on Search, and right-aligned listing price numbers with currency icons.

## [0.1.1] - 2026-12-20

### Fixed

- **Outside-Click Dismiss on Hyprland:** Activated the Wayland outside-press catcher via `handle.set_outside(...)` with a click-through hole matching the popup and multi-monitor support (`outside_all_outputs`), while keeping it disabled for the brief `NoItem` mini-toast.
- **Quick `Ctrl+D` Race Condition on Remote Keyboards:** Switched synthetic copy injection in `/dev/uinput` to non-colliding `RightCtrl` (keeping `LeftAlt` for EU `AltGr` compatibility) and added `modifier_settle_ms` / `post_key_ms` delays so a racing `LeftCtrl` release can no longer turn `Ctrl+Alt+C` into a bare `C` (Character Sheet).
- **Warning-Free Release Builds:** Gated preview-only demo fixtures and imports with `#[cfg(debug_assertions)]` so `--release` compiles with zero warnings.

## [0.1.0] - 2026-12-20

First release of `vein`, a native Linux/Wayland Path of Exile 2 price checker written in Rust with [`anomalyco/rune`](https://github.com/anomalyco/rune) and [`anomalyco/anomaly-rune-ui`](https://github.com/anomalyco/anomaly-rune-ui).

### Added

- **Wayland Layer-Shell Overlay (`vein-overlay`):** Cursor-anchored popup on Hyprland (with generic `zwlr_layer_shell_v1` fallback), mini toast for missing items, Hold-to-Peek and Keep-Open modes, dynamic scrolling modifier list, scrollbars in Settings, wheel/keyboard navigation, and headless `preview` renderer (`cpu_boot`) for offscreen PNG inspection.
- **Safe Item Copy & Gamescope Bridge (`vein-platform`):** `/dev/uinput` copy injection (`Ctrl+Alt+C` / `Ctrl+C` with modifier hygiene), host Wayland + nested Gamescope XWayland clipboard bridge, sentinel polling, and optional clipboard restore.
- **PoE 2 Parser & Smart Pre-Selection (`vein-parser`):** Pure Rust parser with embedded `trade2_stats.json` (plus 24h sync from GGG), modifier origin badges (`ENCH`, `IMP`, `RUNE`, `FRAC`, `DESC`, `EXP`), multiline & `Local`/`Global`/slot qualifiers, `reduced`/`increased` sign flip, `-ies`/`-es` singularization, prefix/suffix sorting with empty slot pseudo filters, and configurable Smart/All/None mod pre-selection.
- **Filter Controls & Instant Buyout:** Compact 3-state Include/Exclude (`+`/`−` / `NOT` group) modifier toggles, searchable fixed unique mods, inline `Base`/`ilvl`/`Req`/`Corrupted`/`AR`/`EV`/`ES` chips (editable when active), `Search` and `Browser` buttons below modifiers, `Instant` status toggle and **Craft of Exile (PoE 2)** (`CoE`) button in footer, delayed or manual search modes, relative listing ages, and **Hideout** instant-buyout travel button with buyout detection (`fee` / `method: "securable"`).
- **Economy Cache (`vein-trade`):** Combined `poe.ninja` + `poe2scout` cache synced on startup and every 24h with sparkline trend labels, volume descriptions, and Ange's Currency Exchange hint for pure currency items.
- **Trade API Client & Auth:** Rate-limited `reqwest` (`rustls-tls`) client for GGG `trade2`, Cloudflare challenge detection (`403` → `Open in Browser` with pre-filled `?q=` URL), passive `X-Rate-Limit-Rules` session auth detection, `0700`/`0600` credential store, and 1-click **Paste cURL** import.
- **Chrome Native Messaging Sync Extension (`extensions/chrome-sync/`):** Local-only Manifest V3 extension (`io.vein.sync`, pinned ID `njojiklbnfmncafiljlmjdgdamanbmhf`) that auto-syncs `POESESSID`, `cf_clearance`, and `User-Agent` from Chrome/Chromium/Brave via stdio framing with zero open ports or external servers, plus `vein install-chrome-host`.
- **Global Shortcuts & Tray:** 3 configurable global shortcuts (Hold, Keep Open, Settings) via Hyprland IPC dynamic binds (consuming PoE 2 chords so the game doesn't act on them), passive `evdev`, XDG Desktop Portal, or manual CLI triggers; StatusNotifierItem (SNI) tray with clipboard price check and live league display; opt-in `Client.txt` watcher.
