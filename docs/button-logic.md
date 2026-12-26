# Screens, Controls, and `Msg` Handler Map

Verified against `blood/vein_app/model.blood`, `blood/vein_app/view_*.blood`,
`blood/vein_app/main.blood`, and `blood/vein_platform/tray.blood` (`v0.8.0`).
All UI state transitions run purely in `apply(model, msg)` and emit `Effect`
variants drained off the UI event loop by `worker.blood` / `worker_bg.blood`.

## Shell & Global Navigation (`view_shell.blood`)

| Control / Shortcut | `Msg` / Handler | Notes |
|---|---|---|
| `F1` | `Msg.Go(.Popup)` | Price-check overlay (`Screen.Popup`) |
| `F2` | `Msg.Go(.Search)` | Unique/currency item search (`Screen.Search`, auto-focuses query) |
| `F3` | `Msg.Go(.Settings)` | Settings window (`Screen.Settings`) |
| `F4` | `Msg.Go(.Wealth)` | Account & Wealth tracker (`Screen.Wealth`, queues `Effect.LoadWealth`) |
| `PageUp` / `PageDown` | `Msg.NavPrevScreen` / `Msg.NavNextScreen` | Cycle top-level screens |
| `F6` | `Msg.CopyUrl` | Copy active `trade2` search URL |
| `Ctrl+V` / `Cmd+V` | `Msg.PasteClipboard` | Paste clipboard item text (when not typing in a field) |
| `Ctrl+D` / `Ctrl+Alt+D` / `Esc` | `Msg.DismissPopup` | Dismiss overlay, skip Awakening, or close modal |
| `S` (Popup) / `B` (Popup, Search) | `Msg.TriggerSearch` / `Msg.OpenBrowser` | Run search / open browser URL |
| `E` / `X` (Popup) | `Msg.NavSecondary` | Secondary contextual action |
| Arrow keys / `Enter` | `Msg.NavUp`/`NavDown`/`NavLeft`/`NavRight`/`NavConfirm` | Keyboard & gamepad navigation (`Search` keeps focus-owned `on_key` for `#4975`) |
| Delete confirmation modal | `Msg.ConfirmPendingDelete` / `Msg.CancelPendingDelete` | Guards chat & regex deletions (`PendingDelete`) |
| Shortcut capture modal | `Msg.CommitRecordedHotkey` / `Msg.CancelRecordHotkey` | Registers capture keys only while `recording_hotkey` is `.Some(_)` |

## Popup — Header & Filters (`view_popup_header.blood`, `view_popup_extras.blood`)

| Control | `Msg` | Notes |
|---|---|---|
| Close (`×`) | `Msg.DismissPopup` | Hides overlay (returns to tray when resident) |
| Wiki / poe2db / CoE links | `Msg.OpenWiki` / `Msg.OpenDb` / `Msg.OpenCoE` | Queues `Effect.OpenUrl` (gated by header link settings) |
| Base type toggle | `Msg.ToggleBaseType` | Matches item base type |
| Corrupted cycle | `Msg.CycleCorrupted` | Cycles corrupted filter |
| Fractured toggle | `Msg.ToggleAllFractured` | Toggles fractured filter |
| Rarity chips | `Msg.SetRarity(RarityFilter)` | Rarity filter selection |
| Spirit toggle | `Msg.ToggleMatchSpirit` | Matches item spirit |
| Open affix toggle | `Msg.ToggleOpenAffix` | Filters open prefix/suffix |
| Numeric chips (`AR`/`EV`/`ES`/`Block%`/weapon/waystone) | `Msg.ToggleNumeric`, `Msg.SetNumericMin`, `Msg.SetNumericMax` | Includes/excludes and edits numeric bounds |
| Smart Relax suggestions | `Msg.ApplyRelax(RelaxAction)` | `view_popup_extras.blood` |
| Check history strip | `Msg.SelectHistory(u64)` | Zero-API-call switch across cached checks |

## Popup — Mods, Results & Footer (`view_popup.blood`)

| Control | `Msg` | Notes |
|---|---|---|
| Mod row left-click | `Msg.CycleMod(u64)` | Cycles mod filter state |
| Mod row right-click (opt-in) | `Msg.ExcludeMod(u64)` | Active when `settings.right_click_exclude_mod == true` (default `false`) |
| Mod origin / pseudo group badge | `Msg.ToggleModOrigin(u64)` / `Msg.ToggleModPseudoGroup(u64)` | Toggles origin or pseudo grouping |
| Mod min / max inputs | `Msg.SetModMin(u64, str)` / `Msg.SetModMax(u64, str)` | Editable range filters |
| Min match count / Exact / Hidden | `Msg.CycleMinMatchCount` / `Msg.ToggleExactValues` / `Msg.ToggleHiddenMods` | Search strictness & visibility |
| Search / Refresh | `Msg.TriggerSearch` | Queues `Effect.RunPriceSearch` |
| Browser / poe.ninja | `Msg.OpenBrowser` / `Msg.OpenNinja(str)` | External trade / economy URLs |
| Listing status / Collapse / Indexed age | `Msg.CycleListingStatus` / `Msg.ToggleCollapseSellers` / `Msg.CycleIndexedAge` | Refines `trade2` listings |
| Listing row hover / select / hideout | `Msg.HoverPopupListing` / `Msg.SelectPopupListing` / `Msg.TravelHideout(u64)` | Queues `Effect.TravelHideout` |
| Paste cURL (auth banner) | `Msg.PasteCurl` | Imports session from clipboard |
| Settings shortcut | `Msg.Go(.Settings)` | Opens Settings screen |

## Item Search (`view_item_search.blood`)

| Control | `Msg` | Notes |
|---|---|---|
| Query input & clear | `Msg.SetSearchQuery(str)` / `Msg.ClearSearchQuery` | Uses `pkg/fuzzy` ranking + `SearchIndexCache` |
| Empty-query `Left`/`Right` / `Alt+Left`/`Alt+Right` | `Msg.NavLeft` / `Msg.NavRight` | Focus-owned `v.on_key` for `#4975` |
| Category chips | `Msg.SetSearchCategory(u64)` | Filters item categories |
| Refresh economy | `Msg.RefreshEconomyNow` | Queues `Effect.RefreshEconomy` (double-click animates burst via `ClickSearchRefresh`) |
| Trade / Wiki / db row actions | `Msg.OpenUniqueTrade(u64)` / `Msg.OpenItemWiki(u64)` / `Msg.OpenItemDb(u64)` | Opens item URLs |
| Close | `Msg.DismissPopup` | Returns/closes |

## Settings (`view_settings.blood`, `view_settings_tabs.blood`)

Six sidebar tabs (`SettingsTab`): **General**, **Appearance**, **Shortcuts**,
**Chat Commands**, **Regex Hotkeys**, and **PoE 2 Account**. Sidebar collapses
to an icon rail via `Msg.ToggleSidebar`.

| Tab / Control | `Msg` | Notes |
|---|---|---|
| **General** — League | `Msg.SetLeague`, `Msg.PickLeague`, `Msg.LoadLeagues`, `Msg.ToggleListingDropdown`, `Msg.SetListing` | Fetches live leagues via `Effect.FetchLeagues` |
| **General** — Language & Search | `Msg.SetGameLanguage`, `Msg.SetAutoSearch`, `Msg.SetStatFillMode`, `Msg.SetStatFillPercent`, `Msg.SetPreselect`, `Msg.SetRulesPreset`, `Msg.SetAlwaysSelect`, `Msg.SetAlwaysIgnore` | 10 PoE 2 languages + declarative `SmartRuleSet` presets |
| **General** — Integrations | `Msg.SetClientPath`, `Msg.DetectClientPath`, `Msg.SetLootFilterPath`, `Msg.PickLootFilter`, `Msg.DetectLootFilter`, `Msg.ReloadLootFilter`, `Msg.ClearLootFilter`, `Msg.ToggleRestore` | Steam/Client.txt auto-detection & loot filter reload |
| **General** — Updates | `Msg.SetUpdateMode`, `Msg.CheckUpdatesNow`, `Msg.DownloadUpdateNow`, `Msg.InstallUpdateNow`, `Msg.OpenUpdateNotes` | In-app release checks & updates (`update_ops.blood`) |
| **General** — Diagnostics & Quit | `Msg.CopyDiagnostics`, `Msg.ClearDiagnostics`, `Msg.CopyWhisperReply`, `Msg.CloseApp` | UTF-8-safe redaction in `diagnostics.blood` |
| **Appearance** | `Msg.ToggleReducedMotion`, `Msg.SetCurrency`, `Msg.ToggleWiki`, `Msg.TogglePoe2db`, `Msg.ToggleCoe`, `Msg.SetResultsPosition` | Shares `render_signature_palette_card` |
| **Shortcuts** | `Msg.StartRecordHotkey`, `Msg.ClearHotkey`, `Msg.ResetShortcuts`, `Msg.SetHotkeyBackend`, `Msg.CopyHyprlandBind` | Plus Sidekick fields: `Msg.ToggleRightClickExcludeMod`, `Msg.ToggleStashScroll`, `Msg.ToggleStashScrollReverse`, `Msg.SetWaystoneRegex`, `Msg.ToggleCompactListings`, `Msg.SetFindItemKey`, `Msg.SetOpenWikiKey`, `Msg.SetOpenCoeKey` |
| **Shortcuts** — Gamepad & HUD | `Msg.ToggleGamepad`, `Msg.SetGamepadDeadzone`, `Msg.SetGamepadChord`, `Msg.ToggleTelemetryHud`, `Msg.ToggleWhisperHud`, `Msg.ToggleZoneReminder` | Linux evdev & Windows XInput |
| **Chat Commands** | `Msg.AddChat`, `Msg.ResetChat`, `Msg.RequestRemoveChat`, `Msg.ChatCommand`, `Msg.ChatDesc`, `Msg.ChatSubmit` | Confirmed via `PendingDelete.Chat` |
| **Regex Hotkeys** | `Msg.AddRegex`, `Msg.ResetRegex`, `Msg.RequestRemoveRegex`, `Msg.RegexLabel`, `Msg.RegexPattern`, `Msg.RegexPaste`, `Msg.CopyRegex` | Confirmed via `PendingDelete.Regex` |
| **PoE 2 Account** | `Msg.RegisterChromeHost` (`Enable Bridge` / `Re-enable bridge`), `Msg.OpenTradeSite`, `Msg.OpenChromeGuide`, `Msg.OpenChromeDownload`, `Msg.ToggleManualSession`, `Msg.SetCredsPoesessid`, `Msg.SetCredsCf`, `Msg.SetCredsUa`, `Msg.ToggleShowPoesessid`, `Msg.ToggleShowCf`, `Msg.SaveCredentials`, `Msg.ClearCf`, `Msg.PasteCurl`, `Msg.SyncAccountData` | Stores credentials privately via `fs_private.c` (`0600` on Linux) |

## Guide / Awakening Onboarding (`view_onboarding.blood`)

Hosted as a modal overlay over Settings when `model.onboarding_open == true`
(or via `--guide` / `Msg.OpenOnboarding`). Starts with the animated `Awakening`
ritual (bypassed when `reduced_motion` or `os_reduced_motion` is active), then
runs **4 steps** (`StepSession`, `StepLeague`, `StepBehavior`, `StepShortcuts`):

- `Msg.SkipAwakening`, `Msg.OnboardingNext`, `Msg.OnboardingPrev`, `Msg.CloseOnboarding`
- `Msg.OpenTradeSite`, `Msg.OpenChromeGuide`, `Msg.OpenChromeDownload`, `Msg.PasteCurl`, `Msg.ToggleOnboardingCurl`
- `Msg.LoadLeagues`, `Msg.PickLeague`, `Msg.SetGameLanguage`, `Msg.SetRulesPreset`, `Msg.SetAutoSearch`
- `Msg.PickLootFilter`, `Msg.ClearLootFilter`, `Msg.SetSettingsTab`

## Themes (`view_themes.blood`)

Displays the **Vein Crimson Signature** preview card (`render_signature_palette_card`,
shared with `Settings → Appearance`). Multi-theme selection is intentionally
paused while the obsidian-and-crimson identity is maintained (`Msg.SetThemeFilter`,
`Msg.PickTheme`, and `Msg.CancelThemePicker` remain defined in `Msg`).

## Telemetry & Whisper Mini-HUD (`view_telemetry.blood`)

- **Telemetry strip** (`render_telemetry_strip`): shows active zone, elapsed
  timer (`MM:SS` / `H:MM:SS`), runs/hr, Lv/hr, div/hr, deaths, `AFK`/`Paused`
  pills, and optional zone/waystone reminder bar.
- **Whisper Mini-HUD** (`render_whisper_mini_hud`): newest-first capped list
  with `Msg.InjectWhisperReply(label, reply)` (routed through `Effect.InjectChat`)
  and `Msg.DismissWhisper`.
- **Gamepad hints** (`render_gamepad_hints`): rendered only when
  `model.gamepad_connected == true`.

## Account & Wealth (`view_wealth.blood`)

| Control | `Msg` | Notes |
|---|---|---|
| Log Active Item | `Msg.LogActiveWealthItem` | Logs current price-checked item into local wealth snapshot |
| Save Snapshot | `Msg.SaveWealthSnapshot` | Queues `Effect.SaveWealthSnapshot` |
| Sync Account | `Msg.SyncAccountData` | Queues `Effect.SyncAccount` (characters & online filters) |
| Close (`Esc`) | `Msg.DismissPopup` | Closes/returns |

Displays an honest **PoE 2 Stash API Pending** banner (`vein_trade.POE2_STASH_API_PENDING_REASON`)
explaining that automated stash scanning awaits official PoE 2 OAuth stash API
support.

## Platform Integration (`main.blood`, `tray.blood`, `cli.blood`)

- **System Tray:** `vein_platform.SystemTray` wraps Linux `StatusNotifierItem`
  (`blood/vein_platform/linux_tray.c`) and Win32 tray (`blood/vein_platform/win_native.c`).
  Runs resident in the tray by default unless `--no-tray` is passed.
- **Gamepad:** `vein_platform.LinuxGamepadListener` (evdev) and
  `vein_platform.WindowsGamepadListener` (XInput) polled inside `main.blood`
  and dispatched via `dispatch_gamepad_action` (`blood/vein_app/app_loop_ops.blood`).
- **IPC & CLI (`cli.blood`):** `probe`, `parse`, `search`, `trigger`,
  `import-curl`, `install-chrome-host`, plus `--headless`, `--json`,
  `--preview`, `--headless-shot`, and `--headless-all`.
