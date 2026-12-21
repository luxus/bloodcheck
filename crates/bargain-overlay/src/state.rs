//! Explicit state machine types for the `bargain_poe2` overlay popup and settings window.

use std::sync::mpsc::Sender;

use anomaly_rune_ui::{PickerOption, PickerState, ShortcutRecorderState, SidebarState};
use bargain_parser::{ParsedItem, PreselectMode, build_preselect_plan, parse_item_default};
use bargain_platform::{
    AppSettings, normalize_auto_search_mode, normalize_hotkey_backend, normalize_listing_status,
    normalize_preselect_mode, normalize_primary_currency, normalize_stat_fill_mode,
};
#[cfg(debug_assertions)]
use bargain_trade::EconomySource;
use bargain_trade::{
    EconomyEntry, PriceCheckResult, PriceDistribution, TradeCredentials, TradeListing,
    now_unix_secs, trade2_browser_url_with_query,
};
use rune::{
    AppHandle, OverlayHandle, SecretInput, SecretVisibility, Shortcut, ShortcutError, TextEdit,
};

pub use crate::filter_state::{
    ItemFilterToggles, LISTING_STATUSES, ModFilterMode, ModFilterRow, NumericFilterField,
    NumericFilterKind, PreferencePatch, apply_preference_patch, auto_search_from_preset,
    auto_search_preset_index, build_sorted_mod_rows, hotkey_backend_from_index,
    hotkey_backend_index, listing_status_from_index, listing_status_index, listing_status_label,
    preselect_mode_from_index, preselect_mode_index, primary_currency_from_index,
    primary_currency_index, stat_fill_mode_from_index, stat_fill_mode_index,
};
use crate::macros::{ChatCommandRow, RegexHotkeyRow, SettingsTab, default_chat_command_rows};
use crate::query_builder::{ModFilterSpec, build_search_request_with_filters};
use crate::worker::WorkerCommand;

const DEMO_ITEM_TEXT: &str = r"Item Class: Body Armours
Rarity: Rare
Brood Coat
Slipstrike Vest
--------
Quality: +20% (augmented)
Evasion Rating: 412 (augmented)
Energy Shield: 164 (augmented)
--------
Requires: Level 65, 86 Dex, 54 Int
--------
Sockets: S S
--------
Item Level: 79
--------
+22% to Fire Resistance (rune)
--------
{ Suffix Modifier Tier: 2 — Resistance }
+38(36-40)% to Cold Resistance
{ Prefix Modifier Tier: 2 — Defences }
+84(74-91)% increased Evasion and Energy Shield
{ Suffix Modifier Tier: 3 — Resistance }
+29(26-30)% to Chaos Resistance
{ Prefix Modifier Tier: 1 — Life }
+112(100-119) to maximum Life";

/// User-initiated hideout travel status for a single listing row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TravelStatus {
    Pending { listing_id: String },
    Sent { listing_id: String },
    NeedsAuth { listing_id: String },
    Failed { listing_id: String, message: String },
}

fn recorder_from_spec(spec: Option<&str>) -> ShortcutRecorderState {
    ShortcutRecorderState::new(spec.and_then(|raw| raw.parse::<Shortcut>().ok()))
}

fn shortcut_spec_string(state: &ShortcutRecorderState) -> Option<String> {
    state.shortcut().map(ToString::to_string)
}

/// Live search outcome for the currently inspected item.
#[derive(Clone, Debug)]
pub enum SearchOutcome {
    Waiting {
        delay_ms: u64,
        browser_url: String,
    },
    ManualReady {
        browser_url: String,
    },
    Searching {
        browser_url: String,
    },
    Results(PriceCheckResult),
    CloudflareChallenge {
        search_url: String,
    },
    RateLimited {
        retry_after_secs: u64,
        browser_url: String,
    },
    SessionExpired {
        browser_url: String,
    },
    Failed {
        message: String,
        browser_url: String,
    },
}

impl SearchOutcome {
    /// Always returns the best available `trade2` browser URL for fallback opening.
    #[must_use]
    pub fn browser_url(&self) -> &str {
        match self {
            Self::Waiting { browser_url, .. }
            | Self::ManualReady { browser_url }
            | Self::Searching { browser_url }
            | Self::RateLimited { browser_url, .. }
            | Self::SessionExpired { browser_url }
            | Self::Failed { browser_url, .. } => browser_url,
            Self::Results(result) => &result.browser_url,
            Self::CloudflareChallenge { search_url } => search_url,
        }
    }
}

/// State of an active parsed item and its interactive trade query/results.
pub struct ActiveCheck {
    pub item: ParsedItem,
    pub raw_text: String,
    pub league: String,
    pub primary_currency: String,
    pub economy: Option<EconomyEntry>,
    pub copy_ms: u128,
    pub search_ms: Option<u128>,
    pub item_filters: ItemFilterToggles,
    pub mods: Vec<ModFilterRow>,
    pub outcome: SearchOutcome,
    pub travel_status: Option<TravelStatus>,
}

impl ActiveCheck {
    /// Initializes an active check with pre-populated mod filters and `Searching` status.
    #[allow(
        clippy::too_many_arguments,
        reason = "constructs an ActiveCheck directly from parsed item, raw text, settings, and optional economy entry"
    )]
    #[must_use]
    pub fn new(
        item: ParsedItem,
        raw_text: String,
        league: String,
        copy_ms: u128,
        tolerance: f64,
        listing_status: &str,
        primary_currency: String,
        preselect_mode: PreselectMode,
        economy: Option<EconomyEntry>,
    ) -> Self {
        let mut item_filters = ItemFilterToggles::for_item(&item, tolerance, listing_status);
        let plan = build_preselect_plan(&item, preselect_mode);
        item_filters.ilvl = NumericFilterField::new_level(item.item_level, plan.preselect_ilvl);
        let mods = build_sorted_mod_rows(&item, &plan, item_filters.min_roll_tolerance);
        let mut active = Self {
            item,
            raw_text,
            league,
            primary_currency,
            economy,
            copy_ms,
            search_ms: None,
            item_filters,
            mods,
            outcome: SearchOutcome::Searching {
                browser_url: String::new(),
            },
            travel_status: None,
        };
        let req = active.build_request();
        let browser_url = trade2_browser_url_with_query(&active.league, None, Some(&req));
        active.outcome = SearchOutcome::Searching { browser_url };
        active
    }

    /// Builds a `trade2` search request from the current UI toggle and min/max edits.
    #[must_use]
    pub fn build_request(&self) -> bargain_trade::TradeSearchRequest {
        let specs: Vec<ModFilterSpec> =
            self.mods.iter().filter_map(ModFilterRow::to_spec).collect();
        build_search_request_with_filters(
            &self.item,
            &self.item_filters.to_spec_for_mods(&self.mods),
            &specs,
        )
    }
}

/// Explicit state machine phase for the Wayland layer-shell price-check popup.
pub enum PriceCheckPhase {
    Hidden,
    Active(Box<ActiveCheck>),
    GameNotFocused { active_class: String },
    NoItem { detail: String },
    Error { message: String },
}

/// Compact representation of an incoming PoE 2 trade whisper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhisperNotice {
    pub sender: String,
    pub message: String,
}

/// Top-level app state backing the Settings window (`App::open()`).
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent orthogonal settings flags: theme polarity, loading, restore clipboard, saving"
)]
pub struct AppState {
    pub worker_tx: Option<Sender<WorkerCommand>>,
    pub app: Option<AppHandle<Self>>,
    pub dark: bool,
    pub theme: String,
    pub theme_picker: PickerState,
    pub league_picker: PickerState,
    pub league: TextEdit,
    pub available_leagues: Vec<String>,
    pub leagues_loading: bool,
    pub economy_loading: bool,
    pub economy_status: String,
    pub poesessid: SecretInput,
    pub cf_clearance: SecretInput,
    pub user_agent: TextEdit,
    pub client_txt_path: TextEdit,
    pub detected_client_txt: Option<String>,
    pub hotkey_hold: ShortcutRecorderState,
    pub hotkey_locked: ShortcutRecorderState,
    pub hotkey_settings: ShortcutRecorderState,
    pub hotkey_backend: String,
    pub active_hotkey_backend_label: String,
    pub restore_clipboard: bool,
    pub auto_search_mode: String,
    pub auto_search_delay_ms: u64,
    pub stat_fill_mode: String,
    pub stat_fill_percent: TextEdit,
    pub primary_currency: String,
    pub preselect_mode: String,
    pub status_message: Option<(String, bool)>,
    pub curl_status: Option<(String, bool)>,
    pub saving: bool,
    pub max_fetch_listings: usize,
    pub listing_status: String,
    pub current_zone: Option<String>,
    pub recent_whispers: Vec<WhisperNotice>,
    pub active_tab: SettingsTab,
    pub sidebar: SidebarState,
    pub chat_commands: Vec<ChatCommandRow>,
    pub regex_hotkeys: Vec<RegexHotkeyRow>,
    pub text_fallback: TextEdit,
    pub recorder_fallback: ShortcutRecorderState,
}

impl AppState {
    /// Non-capturing default placeholder required by `AppSpec::new` before `.init(...)` runs.
    #[must_use]
    pub fn placeholder() -> Self {
        Self {
            worker_tx: None,
            app: None,
            dark: true,
            theme: crate::themes::DEFAULT_THEME_ID.to_owned(),
            theme_picker: PickerState::default(),
            league_picker: PickerState::default(),
            league: TextEdit::new("Standard"),
            available_leagues: Vec::new(),
            leagues_loading: false,
            economy_loading: false,
            economy_status: "Not loaded yet".to_owned(),
            poesessid: SecretInput::empty(),
            cf_clearance: SecretInput::empty(),
            user_agent: TextEdit::new(""),
            client_txt_path: TextEdit::new(""),
            detected_client_txt: None,
            hotkey_hold: recorder_from_spec(Some("ctrl+d")),
            hotkey_locked: recorder_from_spec(Some("ctrl+alt+d")),
            hotkey_settings: recorder_from_spec(Some("ctrl+alt+s")),
            hotkey_backend: "auto".to_owned(),
            active_hotkey_backend_label: "Initializing…".to_owned(),
            restore_clipboard: true,
            auto_search_mode: "delay".to_owned(),
            auto_search_delay_ms: 500,
            stat_fill_mode: "percent".to_owned(),
            stat_fill_percent: TextEdit::new("10"),
            primary_currency: "exalted".to_owned(),
            preselect_mode: "smart".to_owned(),
            status_message: None,
            curl_status: None,
            saving: false,
            max_fetch_listings: 20,
            listing_status: "securable".to_owned(),
            current_zone: None,
            recent_whispers: Vec::new(),
            active_tab: SettingsTab::General,
            sidebar: SidebarState::new(210.0),
            chat_commands: default_chat_command_rows(),
            regex_hotkeys: Vec::new(),
            text_fallback: TextEdit::new(""),
            recorder_fallback: ShortcutRecorderState::new(None),
        }
    }

    /// Constructs Settings state pre-populated from disk and Steam discovery.
    #[allow(
        clippy::too_many_arguments,
        reason = "constructs an ActiveCheck directly from parsed item, settings, and optional economy entry"
    )]
    #[must_use]
    pub fn new(
        worker_tx: Sender<WorkerCommand>,
        settings: &AppSettings,
        credentials: &TradeCredentials,
        detected_client_txt: Option<String>,
        active_hotkey_backend_label: String,
    ) -> Self {
        let initial_client_txt = settings.client_txt_path.clone().unwrap_or_default();

        Self {
            worker_tx: Some(worker_tx),
            app: None,
            dark: settings.dark_mode,
            theme: settings.theme.clone(),
            theme_picker: PickerState::default(),
            league_picker: PickerState::default(),
            league: TextEdit::new(settings.league.clone()),
            available_leagues: Vec::new(),
            leagues_loading: false,
            economy_loading: false,
            economy_status: "Not loaded yet".to_owned(),
            poesessid: SecretInput::new(credentials.poesessid.clone().unwrap_or_default()),
            cf_clearance: SecretInput::new(credentials.cf_clearance.clone().unwrap_or_default()),
            user_agent: TextEdit::new(credentials.user_agent.clone()),
            client_txt_path: TextEdit::new(initial_client_txt),
            detected_client_txt,
            hotkey_hold: recorder_from_spec(settings.hotkey_hold.as_deref()),
            hotkey_locked: recorder_from_spec(settings.hotkey_locked.as_deref()),
            hotkey_settings: recorder_from_spec(settings.hotkey_settings.as_deref()),
            hotkey_backend: settings.hotkey_backend.clone(),
            active_hotkey_backend_label,
            restore_clipboard: settings.restore_clipboard,
            auto_search_mode: settings.auto_search_mode.clone(),
            auto_search_delay_ms: settings.auto_search_delay_ms,
            stat_fill_mode: settings.stat_fill_mode.clone(),
            stat_fill_percent: TextEdit::new(settings.stat_fill_percent.to_string()),
            primary_currency: settings.primary_currency.clone(),
            preselect_mode: settings.preselect_mode.clone(),
            status_message: None,
            curl_status: None,
            saving: false,
            max_fetch_listings: settings.max_fetch_listings,
            listing_status: settings.listing_status.clone(),
            current_zone: None,
            recent_whispers: Vec::new(),
            active_tab: SettingsTab::General,
            sidebar: SidebarState::new(210.0),
            chat_commands: settings
                .chat_commands
                .iter()
                .map(ChatCommandRow::from_config)
                .collect(),
            regex_hotkeys: settings
                .regex_hotkeys
                .iter()
                .map(RegexHotkeyRow::from_config)
                .collect(),
            text_fallback: TextEdit::new(""),
            recorder_fallback: ShortcutRecorderState::new(None),
        }
    }

    /// Validates form fields and dispatches persistence + client reload to the worker thread.
    pub fn submit_save(&mut self) {
        let stat_fill_percent = self
            .stat_fill_percent
            .text
            .trim()
            .parse::<u32>()
            .unwrap_or(10)
            .clamp(0, 50);

        let settings = AppSettings {
            league: self.league.text.clone(),
            hotkey_hold: shortcut_spec_string(&self.hotkey_hold),
            hotkey_locked: shortcut_spec_string(&self.hotkey_locked),
            hotkey_settings: shortcut_spec_string(&self.hotkey_settings),
            hotkey_backend: self.hotkey_backend.clone(),
            client_txt_path: Some(self.client_txt_path.text.clone()),
            restore_clipboard: self.restore_clipboard,
            min_roll_tolerance: 0.9,
            max_fetch_listings: self.max_fetch_listings,
            listing_status: self.listing_status.clone(),
            auto_search_mode: self.auto_search_mode.clone(),
            auto_search_delay_ms: self.auto_search_delay_ms,
            stat_fill_mode: self.stat_fill_mode.clone(),
            stat_fill_percent,
            primary_currency: self.primary_currency.clone(),
            preselect_mode: self.preselect_mode.clone(),
            theme: self.theme.clone(),
            dark_mode: self.dark,
            chat_commands: self.chat_command_configs(),
            regex_hotkeys: self.regex_hotkey_configs(),
        }
        .sanitized();

        let poesessid = self.poesessid.expose_secret(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        });
        let cf_clearance = self.cf_clearance.expose_secret(|s| {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        });
        let credentials = TradeCredentials {
            poesessid,
            cf_clearance,
            user_agent: self.user_agent.text.trim().to_owned(),
        };

        self.league = TextEdit::new(settings.league.clone());
        self.stat_fill_percent = TextEdit::new(settings.stat_fill_percent.to_string());
        self.saving = true;
        self.status_message = Some(("Saving settings…".into(), false));

        let Some(tx) = &self.worker_tx else {
            self.saving = false;
            self.status_message = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx
            .send(WorkerCommand::SaveSettings {
                settings: Box::new(settings),
                credentials,
            })
            .is_err()
        {
            self.saving = false;
            self.status_message = Some(("Worker thread stopped".into(), true));
        }
    }

    /// Requests an immediate bypass-cache reload of `poe.ninja` and `poe2scout` economy data.
    pub fn force_reload_economy(&mut self) {
        let Some(tx) = &self.worker_tx else {
            self.economy_loading = false;
            "Worker thread unavailable".clone_into(&mut self.economy_status);
            return;
        };
        self.economy_loading = true;
        "Refreshing poe.ninja & poe2scout…".clone_into(&mut self.economy_status);
        if tx
            .send(WorkerCommand::RefreshEconomy { force: true })
            .is_err()
        {
            self.economy_loading = false;
            "Worker thread stopped".clone_into(&mut self.economy_status);
        }
    }

    /// Requests the active PoE 2 league list from GGG via the worker thread.
    pub fn request_fetch_leagues(&mut self) {
        self.leagues_loading = true;
        self.status_message = Some(("Loading leagues from trade2…".into(), false));
        let Some(tx) = &self.worker_tx else {
            self.leagues_loading = false;
            self.status_message = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx
            .send(WorkerCommand::FetchLeagues { open_picker: true })
            .is_err()
        {
            self.leagues_loading = false;
            self.status_message = Some(("Worker thread stopped".into(), true));
        }
    }

    /// Builds dropdown options including the current league even before it appears in the fetched list.
    #[must_use]
    pub fn league_picker_options(&self) -> Vec<PickerOption> {
        let mut options: Vec<PickerOption> = self
            .available_leagues
            .iter()
            .map(|id| PickerOption::new(id.clone(), id.clone()))
            .collect();
        let current = self.league.text.trim();
        if !current.is_empty() && !self.available_leagues.iter().any(|id| id == current) {
            options.insert(0, PickerOption::new(current.to_owned(), current.to_owned()));
        }
        options
    }

    /// Opens the inline league picker listbox at the currently selected league.
    pub fn open_league_picker(&mut self) {
        let options = self.league_picker_options();
        if options.is_empty() {
            return;
        }
        let current = {
            let trimmed = self.league.text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        };
        self.league_picker.open(&options, current);
    }

    /// Selects a league inside the Settings window and persists immediately.
    pub fn select_league(&mut self, league: &str) {
        let trimmed = league.trim();
        if trimmed.is_empty() {
            return;
        }
        self.league = TextEdit::new(trimmed);
        self.dispatch_preferences(PreferencePatch {
            league: Some(trimmed.to_owned()),
            ..PreferencePatch::default()
        });
    }

    /// Commits the manually typed league name immediately (e.g. on pressing Enter).
    pub fn commit_league_input(&mut self) {
        let trimmed = self.league.text.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        self.league = TextEdit::new(trimmed.clone());
        self.dispatch_preferences(PreferencePatch {
            league: Some(trimmed),
            ..PreferencePatch::default()
        });
    }

    /// Updates and immediately persists the default `trade2` listing status filter.
    pub fn apply_listing_status(&mut self, status: &str) {
        let normalized = normalize_listing_status(status).to_owned();
        self.listing_status.clone_from(&normalized);
        self.dispatch_preferences(PreferencePatch {
            listing_status: Some(normalized),
            ..PreferencePatch::default()
        });
    }

    /// Updates and immediately persists clipboard restoration after `Ctrl+C`.
    pub fn apply_restore_clipboard(&mut self, enabled: bool) {
        self.restore_clipboard = enabled;
        self.dispatch_preferences(PreferencePatch {
            restore_clipboard: Some(enabled),
            ..PreferencePatch::default()
        });
    }

    /// Updates and immediately persists the auto-search mode and delay preset.
    pub fn apply_auto_search(&mut self, mode: &str, delay_ms: u64) {
        let normalized = normalize_auto_search_mode(mode).to_owned();
        let clamped_delay = delay_ms.clamp(100, 3000);
        self.auto_search_mode.clone_from(&normalized);
        self.auto_search_delay_ms = clamped_delay;
        self.dispatch_preferences(PreferencePatch {
            auto_search_mode: Some(normalized),
            auto_search_delay_ms: Some(clamped_delay),
            ..PreferencePatch::default()
        });
    }

    /// Updates and immediately persists the stat value pre-fill mode (`percent` / `exact`).
    pub fn apply_stat_fill_mode(&mut self, mode: &str) {
        let normalized = normalize_stat_fill_mode(mode).to_owned();
        self.stat_fill_mode.clone_from(&normalized);
        self.dispatch_preferences(PreferencePatch {
            stat_fill_mode: Some(normalized),
            ..PreferencePatch::default()
        });
    }

    /// Commits the `± %` stat fill percentage immediately (e.g. on Enter).
    pub fn commit_stat_fill_percent(&mut self) {
        let pct = self
            .stat_fill_percent
            .text
            .trim()
            .parse::<u32>()
            .unwrap_or(10)
            .clamp(0, 50);
        self.stat_fill_percent = TextEdit::new(pct.to_string());
        self.dispatch_preferences(PreferencePatch {
            stat_fill_percent: Some(pct),
            ..PreferencePatch::default()
        });
    }

    /// Updates and immediately persists the preferred primary base currency (`exalted` / `chaos`).
    pub fn apply_primary_currency(&mut self, currency: &str) {
        let normalized = normalize_primary_currency(currency).to_owned();
        self.primary_currency.clone_from(&normalized);
        self.dispatch_preferences(PreferencePatch {
            primary_currency: Some(normalized),
            ..PreferencePatch::default()
        });
    }

    /// Updates and immediately persists the modifier pre-selection mode (`smart` / `all` / `none`).
    pub fn apply_preselect_mode(&mut self, mode: &str) {
        let normalized = normalize_preselect_mode(mode).to_owned();
        self.preselect_mode.clone_from(&normalized);
        self.dispatch_preferences(PreferencePatch {
            preselect_mode: Some(normalized),
            ..PreferencePatch::default()
        });
    }

    pub(crate) fn dispatch_preferences(&mut self, patch: PreferencePatch) {
        let Some(tx) = &self.worker_tx else {
            self.status_message = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx
            .send(WorkerCommand::UpdatePreferences(Box::new(patch)))
            .is_err()
        {
            self.status_message = Some(("Worker thread stopped".into(), true));
        }
    }

    /// Copies the auto-discovered `Client.txt` path into the input box.
    pub fn use_detected_client_txt(&mut self) {
        if let Some(path) = &self.detected_client_txt {
            self.client_txt_path = TextEdit::new(path.clone());
        }
    }

    /// Toggles masking on the `POESESSID` secret field.
    pub fn toggle_poesessid_visibility(&mut self) {
        let next = match self.poesessid.visibility() {
            SecretVisibility::Hidden => SecretVisibility::Revealed,
            SecretVisibility::Revealed => SecretVisibility::Hidden,
        };
        self.poesessid.set_visibility(next);
    }

    /// Toggles masking on the `cf_clearance` secret field.
    pub fn toggle_cf_clearance_visibility(&mut self) {
        let next = match self.cf_clearance.visibility() {
            SecretVisibility::Hidden => SecretVisibility::Revealed,
            SecretVisibility::Revealed => SecretVisibility::Hidden,
        };
        self.cf_clearance.set_visibility(next);
    }

    /// Hides the Settings window while keeping the overlay daemon running.
    pub fn hide_window(&self) {
        if let Some(app) = &self.app {
            app.hide();
        }
    }

    /// Terminates the worker and exits the daemon cleanly.
    pub fn quit_daemon(&self) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(WorkerCommand::Quit);
        }
        if let Some(app) = &self.app {
            app.quit();
        }
    }

    /// Imports `POESESSID`, `cf_clearance`, and `User-Agent` from a `Copy as cURL` clipboard entry.
    pub fn import_curl_from_clipboard(&mut self) {
        let Some(tx) = &self.worker_tx else {
            let msg = "Worker thread unavailable".to_owned();
            self.curl_status = Some((msg.clone(), true));
            self.status_message = Some((msg, true));
            return;
        };
        let msg = "Importing credentials from clipboard…".to_owned();
        self.curl_status = Some((msg.clone(), false));
        self.status_message = Some((msg, false));
        if tx
            .send(WorkerCommand::ImportCurlFromClipboard {
                retry_overlay_search: false,
            })
            .is_err()
        {
            let err = "Worker thread stopped".to_owned();
            self.curl_status = Some((err.clone(), true));
            self.status_message = Some((err, true));
        }
    }

    /// Applies and persists a new Hold-to-Peek global shortcut immediately.
    ///
    /// # Errors
    /// Returns [`ShortcutError::Backend`] if the background worker channel is unavailable.
    pub fn apply_hotkey_hold(&mut self, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        self.dispatch_hotkey_update(
            next.map(ToString::to_string),
            shortcut_spec_string(&self.hotkey_locked),
            shortcut_spec_string(&self.hotkey_settings),
            self.hotkey_backend.clone(),
        )
    }

    /// Applies and persists a new Keep-Open global shortcut immediately.
    ///
    /// # Errors
    /// Returns [`ShortcutError::Backend`] if the background worker channel is unavailable.
    pub fn apply_hotkey_locked(&mut self, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        self.dispatch_hotkey_update(
            shortcut_spec_string(&self.hotkey_hold),
            next.map(ToString::to_string),
            shortcut_spec_string(&self.hotkey_settings),
            self.hotkey_backend.clone(),
        )
    }

    /// Applies and persists a new Open-Settings global shortcut immediately.
    ///
    /// # Errors
    /// Returns [`ShortcutError::Backend`] if the background worker channel is unavailable.
    pub fn apply_hotkey_settings(&mut self, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        self.dispatch_hotkey_update(
            shortcut_spec_string(&self.hotkey_hold),
            shortcut_spec_string(&self.hotkey_locked),
            next.map(ToString::to_string),
            self.hotkey_backend.clone(),
        )
    }

    /// Switches the preferred global shortcut backend (`auto` / `portal` / `manual`).
    pub fn set_hotkey_backend(&mut self, raw: &str) {
        let normalized = normalize_hotkey_backend(raw).to_owned();
        if self.hotkey_backend == normalized {
            return;
        }
        self.hotkey_backend.clone_from(&normalized);
        let _ = self.dispatch_hotkey_update(
            shortcut_spec_string(&self.hotkey_hold),
            shortcut_spec_string(&self.hotkey_locked),
            shortcut_spec_string(&self.hotkey_settings),
            normalized,
        );
    }

    fn dispatch_hotkey_update(
        &mut self,
        hotkey_hold: Option<String>,
        hotkey_locked: Option<String>,
        hotkey_settings: Option<String>,
        hotkey_backend: String,
    ) -> Result<(), ShortcutError> {
        let Some(tx) = &self.worker_tx else {
            return Err(ShortcutError::Backend("worker thread unavailable".into()));
        };
        tx.send(WorkerCommand::UpdateHotkeys {
            hotkey_hold,
            hotkey_locked,
            hotkey_settings,
            hotkey_backend,
        })
        .map_err(|_| ShortcutError::Backend("worker thread stopped".into()))
    }

    /// Copies text to the clipboard via the worker thread and updates the status callout.
    pub fn copy_text(&mut self, text: String, confirmation: &'static str) {
        let Some(tx) = &self.worker_tx else {
            self.status_message = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx.send(WorkerCommand::CopyText(text)).is_ok() {
            self.status_message = Some((confirmation.into(), false));
        } else {
            self.status_message = Some(("Worker thread stopped".into(), true));
        }
    }
}

/// State owned by the transparent Wayland layer-shell overlay surface.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent overlay flags: keyboard grab, hold-to-peek, user-pinned, saved POESESSID"
)]
pub struct OverlayState {
    pub phase: PriceCheckPhase,
    pub request_seq: u64,
    pub keys_active: bool,
    pub hold_active: bool,
    pub hold_pinned: bool,
    pub has_poesessid: bool,
    pub dark: bool,
    pub theme: String,
    pub popup_height: f32,
    pub worker_tx: Sender<WorkerCommand>,
    pub app: Option<AppHandle<AppState>>,
    pub overlay: Option<OverlayHandle<Self>>,
    pub recent_whisper: Option<WhisperNotice>,
}

impl OverlayState {
    /// Creates the initial hidden overlay state.
    #[must_use]
    pub const fn new(app: Option<AppHandle<AppState>>, worker_tx: Sender<WorkerCommand>) -> Self {
        Self {
            phase: PriceCheckPhase::Hidden,
            request_seq: 0,
            keys_active: false,
            hold_active: false,
            hold_pinned: false,
            has_poesessid: false,
            dark: true,
            theme: String::new(),
            popup_height: crate::worker::OVERLAY_HEIGHT,
            worker_tx,
            app,
            overlay: None,
            recent_whisper: None,
        }
    }

    /// Pins a Hold-to-Peek overlay so releasing the shortcut keeps it open.
    pub fn pin_overlay(&mut self) {
        if self.hold_active {
            self.hold_pinned = true;
        }
        if !self.keys_active
            && let Some(handle) = &self.overlay
        {
            handle.request_keys();
            self.keys_active = true;
        }
    }

    /// Dismisses a Hold-to-Peek overlay on key release unless pinned or showing a timed toast.
    pub fn release_hold(&mut self) -> bool {
        if !self.hold_active {
            return false;
        }
        self.hold_active = false;
        if self.hold_pinned || matches!(self.phase, PriceCheckPhase::NoItem { .. }) {
            return false;
        }
        self.dismiss();
        true
    }

    /// Imports cookies from a `Copy as cURL` clipboard entry and retries the active search.
    pub fn import_curl_from_clipboard(&mut self) {
        let _ = self.worker_tx.send(WorkerCommand::ImportCurlFromClipboard {
            retry_overlay_search: true,
        });
    }

    /// Cycles Instant Buyout / All Online / Online / Any and immediately re-searches.
    pub fn cycle_listing_status(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            let next_idx = (listing_status_index(&active.item_filters.listing_status) + 1)
                % LISTING_STATUSES.len();
            listing_status_from_index(next_idx).clone_into(&mut active.item_filters.listing_status);
            self.trigger_research();
        }
    }

    /// Sends a user-action clipboard copy request to the worker thread.
    pub fn copy_text(&self, text: String) {
        let _ = self.worker_tx.send(WorkerCommand::CopyText(text));
    }

    /// Dismisses the recent whisper notification strip inside the popup.
    pub fn dismiss_whisper(&mut self) {
        self.recent_whisper = None;
    }

    /// Dismisses a `NoItem` mini-toast only if the popup is still showing `expected_seq`.
    pub fn dismiss_if_no_item(&mut self, expected_seq: u64) {
        if self.request_seq == expected_seq && matches!(self.phase, PriceCheckPhase::NoItem { .. })
        {
            self.dismiss();
        }
    }

    /// Activates the fullscreen outside-press catcher with a click-through hole matching the popup.
    pub fn enable_outside(&self, width: f32, height: f32) {
        if let Some(handle) = &self.overlay {
            handle.set_outside(Some(rune::OutsideArea {
                holes: vec![[0.0, 0.0, width, height]],
                bands: [0.0; 4],
            }));
        }
    }

    /// Disables the fullscreen outside-press catcher (used for auto-dismissing mini-toasts).
    pub fn disable_outside(&self) {
        if let Some(handle) = &self.overlay {
            handle.set_outside(None);
        }
    }

    /// Releases keyboard focus if held, cancels any pending delayed search, and hides the overlay.
    pub fn dismiss(&mut self) {
        let _ = self.worker_tx.send(WorkerCommand::CancelPendingSearch);
        if let Some(handle) = &self.overlay {
            handle.set_outside(None);
            if self.keys_active {
                handle.release_keys();
                self.keys_active = false;
            }
            handle.hide();
        }
        self.phase = PriceCheckPhase::Hidden;
        self.hold_active = false;
        self.hold_pinned = false;
    }

    /// Requests keyboard focus for interactive min/max text input inside the overlay.
    pub fn request_keys(&mut self) {
        self.pin_overlay();
        let _ = self.worker_tx.send(WorkerCommand::CancelPendingSearch);
        if let PriceCheckPhase::Active(active) = &mut self.phase
            && matches!(active.outcome, SearchOutcome::Waiting { .. })
        {
            let browser_url = active.outcome.browser_url().to_owned();
            active.outcome = SearchOutcome::ManualReady { browser_url };
        }
        if let Some(handle) = &self.overlay {
            handle.request_keys();
            self.keys_active = true;
        }
    }

    /// Triggers a delayed auto-search only if the popup is still waiting on `expected_seq`.
    pub fn trigger_pending_search(&mut self, expected_seq: u64) {
        if self.request_seq != expected_seq {
            return;
        }
        if let PriceCheckPhase::Active(active) = &self.phase
            && matches!(active.outcome, SearchOutcome::Waiting { .. })
        {
            self.trigger_research();
        }
    }

    pub(crate) fn reschedule_if_waiting(&self) {
        if let PriceCheckPhase::Active(active) = &self.phase
            && matches!(active.outcome, SearchOutcome::Waiting { .. })
        {
            let _ = self
                .worker_tx
                .send(WorkerCommand::ReschedulePendingSearch(self.request_seq));
        }
    }

    /// Releases keyboard focus back to the underlying game window.
    pub fn release_keys(&mut self) {
        if let Some(handle) = &self.overlay {
            handle.release_keys();
            self.keys_active = false;
        }
    }

    /// Opens the main Settings window while releasing overlay keyboard grab.
    pub fn open_settings(&mut self) {
        self.release_keys();
        if let Some(app) = &self.app {
            app.open();
        }
    }

    /// Cycles a modifier row's filter mode (`Off -> + -> − -> Off`) when it has a resolved stat ID.
    pub fn toggle_mod(&mut self, index: usize) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase
            && let Some(row) = active.mods.get_mut(index)
        {
            row.cycle_mode();
        }
        self.reschedule_if_waiting();
    }

    /// Directly toggles `Exclude (−)` / `Off` on a modifier row (right-click shortcut).
    pub fn toggle_mod_exclude(&mut self, index: usize) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase
            && let Some(row) = active.mods.get_mut(index)
        {
            row.toggle_exclude();
        }
        self.reschedule_if_waiting();
    }

    pub fn toggle_base_type(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_base_type = !active.item_filters.match_base_type;
        }
        self.reschedule_if_waiting();
    }

    fn numeric_field_mut(
        active: &mut ActiveCheck,
        kind: NumericFilterKind,
    ) -> &mut NumericFilterField {
        match kind {
            NumericFilterKind::Ilvl => &mut active.item_filters.ilvl,
            NumericFilterKind::ReqLevel => &mut active.item_filters.req_lvl,
            NumericFilterKind::Armour => &mut active.item_filters.armour,
            NumericFilterKind::Evasion => &mut active.item_filters.evasion,
            NumericFilterKind::EnergyShield => &mut active.item_filters.energy_shield,
        }
    }

    /// Cycles a numeric chip (`ilvl`, `Req Lvl`, `AR`, `EV`, `ES`) on left-click.
    pub fn cycle_numeric_filter(&mut self, kind: NumericFilterKind) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            let zero_prefers_exclude = matches!(
                kind,
                NumericFilterKind::Armour
                    | NumericFilterKind::Evasion
                    | NumericFilterKind::EnergyShield
            );
            Self::numeric_field_mut(active, kind).cycle(zero_prefers_exclude);
        }
        self.reschedule_if_waiting();
    }

    /// Directly toggles `Exclude (−)` / `Off` on a numeric chip on right-click.
    pub fn exclude_numeric_filter(&mut self, kind: NumericFilterKind) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            Self::numeric_field_mut(active, kind).toggle_exclude();
        }
        self.reschedule_if_waiting();
    }

    /// Steps a numeric chip bound via scroll wheel or arrow keys.
    pub fn step_numeric_filter(&mut self, kind: NumericFilterKind, steps: i32) {
        self.pin_overlay();
        let changed = if let PriceCheckPhase::Active(active) = &mut self.phase {
            Self::numeric_field_mut(active, kind).step(steps)
        } else {
            false
        };
        if changed {
            self.reschedule_if_waiting();
        }
    }

    /// Returns a mutable reference to a numeric chip's inline editor.
    pub fn numeric_filter_edit_mut(&mut self, kind: NumericFilterKind) -> Option<&mut TextEdit> {
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            return Some(&mut Self::numeric_field_mut(active, kind).edit);
        }
        None
    }

    pub fn toggle_spirit(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_spirit = !active.item_filters.match_spirit;
        }
        self.reschedule_if_waiting();
    }

    pub fn toggle_dps(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_dps = !active.item_filters.match_dps;
        }
        self.reschedule_if_waiting();
    }

    pub fn toggle_corrupted(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_corrupted = !active.item_filters.match_corrupted;
        }
        self.reschedule_if_waiting();
    }

    /// Returns a mutable reference to row `index`'s minimum value editor.
    pub fn mod_min_edit_mut(&mut self, index: usize) -> Option<&mut TextEdit> {
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            return active.mods.get_mut(index).map(|row| &mut row.min_edit);
        }
        None
    }

    /// Returns a mutable reference to row `index`'s maximum value editor.
    pub fn mod_max_edit_mut(&mut self, index: usize) -> Option<&mut TextEdit> {
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            return active.mods.get_mut(index).map(|row| &mut row.max_edit);
        }
        None
    }

    /// Steps a modifier row's `min` or `max` bound via scroll wheel or arrow keys.
    pub fn step_mod_bound(&mut self, index: usize, is_min: bool, steps: i32) {
        self.pin_overlay();
        let changed = if let PriceCheckPhase::Active(active) = &mut self.phase
            && let Some(row) = active.mods.get_mut(index)
        {
            row.step_bound(is_min, steps)
        } else {
            false
        };
        if changed {
            self.reschedule_if_waiting();
        }
    }

    /// Records that a buyout listing lacks a `hideout_token` because `POESESSID` is missing.
    pub fn require_hideout_auth(&mut self, listing_id: String) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.travel_status = Some(TravelStatus::NeedsAuth { listing_id });
        }
    }

    /// Dispatches a manual, user-clicked hideout travel request for one listing row.
    pub fn travel_to_hideout(&mut self, listing_id: String, hideout_token: String) {
        self.pin_overlay();
        let browser_url = if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.travel_status = Some(TravelStatus::Pending {
                listing_id: listing_id.clone(),
            });
            active.outcome.browser_url().to_owned()
        } else {
            return;
        };
        let _ = self.worker_tx.send(WorkerCommand::TravelToHideout {
            listing_id,
            hideout_token,
            browser_url,
        });
    }

    /// Applies the worker outcome of a hideout travel request to the active overlay.
    pub fn on_travel_result(&mut self, listing_id: &str, result: Result<(), String>) {
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.travel_status = Some(match result {
                Ok(()) => TravelStatus::Sent {
                    listing_id: listing_id.to_owned(),
                },
                Err(message) => TravelStatus::Failed {
                    listing_id: listing_id.to_owned(),
                    message,
                },
            });
        }
    }

    /// Dispatches a fresh `trade2` search from current filters while keeping `Escape` responsive.
    pub fn trigger_research(&mut self) {
        self.pin_overlay();
        let next_seq = self.request_seq.wrapping_add(1);
        let (league, request) = match &self.phase {
            PriceCheckPhase::Active(active) => (active.league.clone(), active.build_request()),
            _ => return,
        };
        let browser_url = trade2_browser_url_with_query(&league, None, Some(&request));
        self.request_seq = next_seq;
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.search_ms = None;
            active.travel_status = None;
            active.outcome = SearchOutcome::Searching { browser_url };
        }
        let _ = self.worker_tx.send(WorkerCommand::SearchItem {
            seq: next_seq,
            league,
            request: Box::new(request),
        });
    }
}

fn demo_iso_ago(secs_ago: u64) -> String {
    let ts = now_unix_secs().saturating_sub(secs_ago);
    let days = (ts / 86_400).cast_signed();
    let rem = ts % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Builds an offline demo [`ActiveCheck`] using a realistic PoE 2 rare item and listings.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "offline demo fixture with sample listings"
)]
pub fn sample_demo_active(league: &str, listing_status: &str) -> ActiveCheck {
    let item = parse_item_default(DEMO_ITEM_TEXT).unwrap_or_else(|_| ParsedItem {
        item_class: "Body Armours".into(),
        rarity: Some(bargain_parser::Rarity::Rare),
        name: Some("Brood Coat".into()),
        base_type: Some("Slipstrike Vest".into()),
        item_level: Some(79),
        quality: Some(20),
        ..ParsedItem::default()
    });

    let mut active = ActiveCheck::new(
        item,
        DEMO_ITEM_TEXT.to_owned(),
        league.to_owned(),
        38,
        0.9,
        listing_status,
        "exalted".to_owned(),
        PreselectMode::Smart,
        None,
    );
    active.item_filters.armour.toggle_exclude();
    let browser_url = trade2_browser_url_with_query(league, None, Some(&active.build_request()));
    active.search_ms = Some(184);
    active.outcome = SearchOutcome::Results(PriceCheckResult {
        query_id: "demo-preview".into(),
        total: 42,
        browser_url,
        session_authenticated: true,
        distribution: Some(PriceDistribution {
            currency: "exalted".into(),
            count: 6,
            min: 15.0,
            p25: 20.0,
            median: 28.0,
            p75: 40.0,
            max: 65.0,
        }),
        listings: vec![
            TradeListing {
                id: "l1".into(),
                account_name: "Kaelen_PoE2".into(),
                amount: 15.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(42)),
                listed_times: 1,
                hideout_token: Some("demo-1".into()),
                has_buyout: true,
            },
            TradeListing {
                id: "l2".into(),
                account_name: "SableWarden".into(),
                amount: 20.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(720)),
                listed_times: 2,
                hideout_token: Some("demo-2".into()),
                has_buyout: true,
            },
            TradeListing {
                id: "l3".into(),
                account_name: "IronVault".into(),
                amount: 25.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(2_400)),
                listed_times: 1,
                hideout_token: Some("demo-3".into()),
                has_buyout: true,
            },
            TradeListing {
                id: "l4".into(),
                account_name: "VesperTrade".into(),
                amount: 31.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(7_200)),
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "l5".into(),
                account_name: "DuskRunner".into(),
                amount: 40.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(18_000)),
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
            TradeListing {
                id: "l6".into(),
                account_name: "AmberRelic".into(),
                amount: 65.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(172_800)),
                listed_times: 3,
                hideout_token: None,
                has_buyout: false,
            },
        ],
    });
    active
}

#[cfg(debug_assertions)]
const DEMO_CURRENCY_TEXT: &str = r"Item Class: Stackable Currency
Rarity: Currency
Artificer's Orb
--------
Stack Size: 5/20
--------
Adds an Augment Socket to a Martial Weapon or Armour
--------
Right click this item then left click an item to apply it.
Shift click to unstack.";

/// Builds an offline demo currency [`ActiveCheck`] with `poe.ninja` price and 7d sparkline.
#[cfg(debug_assertions)]
#[must_use]
pub fn sample_demo_currency(league: &str) -> ActiveCheck {
    let item = parse_item_default(DEMO_CURRENCY_TEXT).unwrap_or_else(|_| ParsedItem {
        item_class: "Stackable Currency".into(),
        rarity: Some(bargain_parser::Rarity::Currency),
        base_type: Some("Artificer's Orb".into()),
        ..ParsedItem::default()
    });
    let entry = EconomyEntry {
        name: "Artificer's Orb".into(),
        base_type: None,
        category: "Currency".into(),
        source: EconomySource::PoeNinja,
        chaos_value: 0.08,
        exalted_value: 1.07,
        divine_value: 0.003,
        sparkline: vec![1.94, 1.72, 1.60, 1.41, 1.25, 1.09, 1.07],
        sparkline_days: Some(7),
        change_pct: Some(-44.8),
        volume: Some(38.52),
        volume_currency: Some("divine".into()),
        details_url: Some("https://poe.ninja/poe2/economy/standard/artificers-orb".into()),
    };
    let mut active = ActiveCheck::new(
        item,
        DEMO_CURRENCY_TEXT.to_owned(),
        league.to_owned(),
        22,
        0.9,
        "securable",
        "exalted".to_owned(),
        PreselectMode::Smart,
        Some(entry),
    );
    let browser_url = trade2_browser_url_with_query(league, None, Some(&active.build_request()));
    active.outcome = SearchOutcome::ManualReady { browser_url };
    active
}

#[cfg(debug_assertions)]
const DEMO_UNIQUE_TEXT: &str = r"Item Class: Belts
Rarity: Unique
Byrnabas
Wide Belt
--------
Requires: Level 14
--------
Item Level: 80
--------
{ Corruption Enhancement — Attribute }
+12(10-15) to Intelligence
--------
{ Implicit Modifier }
21(20-30)% increased Flask Charges gained
{ Implicit Modifier — Charm }
Has 2(1-2) Charm Slots
--------
Grants Skill: Level 17 Storm Caster (Max Level 18)
--------
{ Unique Modifier — Mana }
+58(40-60) to maximum Mana
{ Unique Modifier — Life }
8.8(7-12) Life Regeneration per second
{ Unique Modifier }
Storm Skills have +1 to Limit
{ Unique Modifier }
+40(30-40)% to Lightning Resistance
Cannot be Shocked — Unscalable Value
--------
The Brinerot sail without fear of storms.
--------
Corrupted";

/// Builds an offline demo unique [`ActiveCheck`] with `poe2scout` price, sparkline, and listings.
#[cfg(debug_assertions)]
#[must_use]
pub fn sample_demo_unique(league: &str, listing_status: &str) -> ActiveCheck {
    let item = parse_item_default(DEMO_UNIQUE_TEXT).unwrap_or_else(|_| ParsedItem {
        item_class: "Belts".into(),
        rarity: Some(bargain_parser::Rarity::Unique),
        name: Some("Byrnabas".into()),
        base_type: Some("Wide Belt".into()),
        item_level: Some(80),
        ..ParsedItem::default()
    });
    let entry = EconomyEntry {
        name: "Byrnabas".into(),
        base_type: Some("Wide Belt".into()),
        category: "Unique accessory".into(),
        source: EconomySource::Poe2Scout,
        chaos_value: 2.0,
        exalted_value: 28.0,
        divine_value: 0.08,
        sparkline: vec![34.0, 32.0, 30.0, 29.0, 27.0, 28.0],
        sparkline_days: Some(6),
        change_pct: Some(-17.6),
        volume: Some(142.0),
        volume_currency: None,
        details_url: None,
    };
    let mut active = ActiveCheck::new(
        item,
        DEMO_UNIQUE_TEXT.to_owned(),
        league.to_owned(),
        37,
        0.9,
        listing_status,
        "exalted".to_owned(),
        PreselectMode::Smart,
        Some(entry),
    );
    if let Some(last) = active.mods.last_mut()
        && last.stat_id.is_some()
    {
        last.mode = ModFilterMode::Exclude;
    }
    let browser_url = trade2_browser_url_with_query(league, None, Some(&active.build_request()));
    active.search_ms = Some(142);
    active.outcome = SearchOutcome::Results(PriceCheckResult {
        query_id: "demo-unique".into(),
        total: 142,
        browser_url,
        session_authenticated: true,
        distribution: Some(PriceDistribution {
            currency: "exalted".into(),
            count: 3,
            min: 20.0,
            p25: 24.0,
            median: 28.0,
            p75: 35.0,
            max: 45.0,
        }),
        listings: vec![
            TradeListing {
                id: "u1".into(),
                account_name: "StormRider#2450".into(),
                amount: 20.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(95)),
                listed_times: 1,
                hideout_token: Some("demo-u1".into()),
                has_buyout: true,
            },
            TradeListing {
                id: "u2".into(),
                account_name: "Brinerot#7878".into(),
                amount: 28.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(2_700)),
                listed_times: 2,
                hideout_token: Some("demo-u2".into()),
                has_buyout: true,
            },
            TradeListing {
                id: "u3".into(),
                account_name: "Metalloids#4036".into(),
                amount: 35.0,
                currency: "exalted".into(),
                indexed: Some(demo_iso_ago(11_400)),
                listed_times: 1,
                hideout_token: None,
                has_buyout: false,
            },
        ],
    });
    active
}
