# Button and Action Logic Inventory

Source of truth: `../bargain_poe2/crates/bargain-overlay/src/*.rs`.
Rows show the Rust handler and the Blood destination/status.

## Popup header (`popup_header.rs`)

| Button | Rust handler | Blood |
|---|---|---|
| `×` close | `OverlayState::dismiss` | `Msg.Close` |
| `Settings` | `OverlayState::open_settings` | `Msg.Go(.Settings)` |
| `Wiki` | `safe_open_url(poe2wiki_url)` | `Msg.OpenWiki` → `xdg-open` |
| `db` | `safe_open_url(poe2db_url)` | `Msg.OpenDb` |
| `CoE` | `safe_open_url(craft_of_exile_poe2_url)` | `Msg.OpenCoE` |
| Base toggle | `toggle_base_type` | `Msg` not wired yet (needs `ItemFilterSpec.match_base_type`) |
| Corrupted cycle | `cycle_corrupted_filter` | not wired yet |
| Fractured toggle | `toggle_all_fractured` | not wired yet |
| Rarity chips | `toggle_rarity_filter` | not wired yet |
| Spirit toggle | `toggle_spirit` | not wired yet |
| Numeric chips (ilvl/Req/AR/EV/ES/DPS/APS/…) | `cycle_numeric_filter(kind)` | display only |
| Numeric right-click | `exclude_numeric_filter(kind)` | not wired |
| Numeric scroll | `step_numeric_filter` | not wired |
| Mod row | `toggle_mod(index)` (`Off → + → −`) | display only |
| Mod row right-click | `toggle_mod_exclude(index)` | not wired |
| Mod origin badge | `toggle_mod_origin(index)` | not wired |
| Min/max edit | `mod_min_edit_mut` / `mod_max_edit_mut` | read-only min text |
| Keys recorder | `request_keys` | not wired |

## Popup footer / price panel (`popup_footer.rs`, `popup_view.rs`)

| Button | Rust handler | Blood |
|---|---|---|
| Search | `trigger_research` | `Msg.SearchItem` (name search) / `Refresh` |
| Browser | copy/open search URL | `Msg.OpenBrowser` |
| Listing status | `cycle_listing_status` | settings segmented only |
| Hold · Pin | `pin_overlay` | window stays open |
| Hideout | `travel_to_hideout` worker | `Msg.Hideout(i)` |
| Listing seller copy | `copy_text` | not wired |
| Whisper dismiss | `dismiss_whisper` | not ported |

## Settings tabs (`settings_tabs.rs`, `settings_view.rs`)

| Button | Rust handler | Blood |
|---|---|---|
| Sidebar tabs | `set_active_tab` | `Msg.Tab(i)` |
| Listing status segmented | apply setting | `Msg.SetListing` |
| Auto search segmented | apply setting | `Msg.SetAutoSearch` |
| Fill stat values | apply setting | `Msg.SetStatFill` |
| Preselect Smart/All/None | apply setting | `Msg.SetPreselect` |
| Always select/ignore | apply setting | fields not added yet |
| Load Leagues | worker fetch | not ported |
| Force Reload economy | economy worker | not ported (economy missing) |
| Add chat command | `add_chat_command` | `Msg.AddChat` |
| Reset chat commands | `reset_chat_commands` | `Msg.ResetChat` |
| Remove chat command | `remove_chat_command` | `Msg.RemoveChat(i)` |
| Chat hotkey recorder | `apply_macros_hotkey_change` | text field |
| Add regex | `add_regex_hotkey` | `Msg.AddRegex` |
| Remove regex | `remove_regex_hotkey` | `Msg.RemoveRegex(i)` |
| Copy regex | `copy_regex_hotkey` | `Msg.CopyRegex(i)` |
| Regex hotkey recorder | `apply_macros_hotkey_change` | text field |
| Import cURL | `import_curl_from_clipboard` | not ported |
| POESESSID visibility | `toggle_poesessid_visibility` | not ported |
| Detected Client.txt | `use_detected_client_txt` | not ported |
| Quit daemon | `quit_daemon` | `Msg.Close` |

## Theme selector (`theme_selector.rs`)

| Button | Rust handler | Blood |
|---|---|---|
| Open theme picker | `open_theme_selector` | `Msg.Go(.Themes)` |
| Query change | `on_theme_query_changed` | not ported (no search) |
| Pick theme | `commit_theme_selector(id)` | `Msg.PickTheme(i)` (stores id only) |

## Onboarding (`onboarding_view.rs`)

| Button | Rust handler | Blood |
|---|---|---|
| Close guide | `set_setup_dismissed(true)` | `Msg.Go(.Popup)` |
| Download / Guide / Open trade2 | `safe_open_url` | `Msg.OpenUrl` targets not wired |
| Paste cURL | `import_curl_from_clipboard` | not ported |
| PoE 2 Account | `open_settings(Account)` | `Msg.Tab(4)` |
| Load leagues | `request_fetch_leagues_in_guide` | not ported |
| Customize shortcuts | open settings(Shortcuts) | `Msg.Tab(1)` |
| Done | `set_setup_dismissed(true)` | `Msg.Go(.Popup)` |
| Chrome host buttons | `open_chrome_extension_folder`, `install_chrome_host` | not ported |

## Item search (`item_search.rs`)

| Button | Rust handler | Blood |
|---|---|---|
| Categories | `set_item_search_category` | not ported |
| Refresh economy | economy worker | not ported |
| Trade / Wiki / db | open URL | `Msg.OpenUrl` available |
| Close | `dismiss` | `Msg.Close` |
| Settings | `open_settings` | `Msg.Go(.Settings)` |

## Platform actions (`worker.rs`, `platform_bridge.rs`)

| Action | Rust handler | Blood |
|---|---|---|
| Open URL/clipboard | `safe_open_url`, clipboard worker | `std.sys.Process` + `Window.clipboard_write` |
| Price check | clipboard → parser → query → search | ported |
| Travel to hideout | `WorkerCommand::Travel` | `TradeClient.travel_to_hideout` |
| Tray/updater/hotkeys | platform/updater | not ported |

## Next wiring order

1. `ItemFilterSpec` + mod filters in the model, so base/rarity/corrupted/fractured/
   spirit/numeric/mod toggles re-run `build_search_request_with_filters`.
2. Numeric chip cycling and mod `Off/+/-` with the same filters.
3. Leagues fetch, import cURL, POESESSID/Client.txt actions.
4. Economy/updater/tray/item-search handlers.
