//! Explicit state machine types for the `bargain_poe2` overlay popup and settings window.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;

static NEXT_REQUEST_SEQ: AtomicU64 = AtomicU64::new(1);

/// Allocates a monotonically increasing request sequence shared by UI and worker threads.
pub(crate) fn next_request_seq() -> u64 {
    NEXT_REQUEST_SEQ.fetch_add(1, Ordering::Relaxed)
}

use anomaly_rune_ui::{
    PickerOption, PickerState, ShortcutRecorderState, SidebarState, Toast, ToastHost,
};
use bargain_parser::{
    ParsedItem, PreselectMode, PreselectOverrides, WaystoneWarning, analyze_waystone_dangers,
    build_preselect_plan_with_overrides,
};
use bargain_platform::{
    AppSettings, normalize_auto_search_mode, normalize_hotkey_backend, normalize_listing_status,
    normalize_preselect_mode, normalize_primary_currency, normalize_stat_fill_mode,
};
use bargain_trade::{
    EconomyEntry, EconomySnapshot, PriceCheckResult, TradeCredentials,
    trade2_browser_url_with_query,
};
use rune::{
    AppHandle, OverlayHandle, SecretInput, SecretVisibility, Shortcut, ShortcutError, TextEdit,
};

pub use crate::demo_fixtures::sample_demo_active;
#[cfg(debug_assertions)]
pub use crate::demo_fixtures::{sample_demo_currency, sample_demo_unique};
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
    pub waystone_dangers: Vec<WaystoneWarning>,
    pub copy_ms: u128,
    pub search_ms: Option<u128>,
    pub item_filters: ItemFilterToggles,
    pub mods: Vec<ModFilterRow>,
    pub outcome: SearchOutcome,
    pub travel_status: Option<TravelStatus>,
}

impl ActiveCheck {
    /// Initializes an active check with default preselect overrides and no economy snapshot.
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
        Self::new_with_options(
            item,
            raw_text,
            league,
            copy_ms,
            tolerance,
            listing_status,
            primary_currency,
            preselect_mode,
            &PreselectOverrides::default(),
            economy,
            None,
        )
    }

    /// Initializes an active check with user keyword overrides and an optional economy snapshot.
    #[allow(
        clippy::too_many_arguments,
        reason = "constructs an ActiveCheck directly from parsed item, overrides, and economy context"
    )]
    #[must_use]
    pub fn new_with_options(
        item: ParsedItem,
        raw_text: String,
        league: String,
        copy_ms: u128,
        tolerance: f64,
        listing_status: &str,
        primary_currency: String,
        preselect_mode: PreselectMode,
        overrides: &PreselectOverrides,
        economy: Option<EconomyEntry>,
        economy_snapshot: Option<&EconomySnapshot>,
    ) -> Self {
        let mut item_filters = ItemFilterToggles::for_item(&item, tolerance, listing_status);
        let plan = build_preselect_plan_with_overrides(&item, preselect_mode, overrides);
        item_filters.ilvl = NumericFilterField::new_level(item.item_level, plan.preselect_ilvl);
        let waystone_dangers = analyze_waystone_dangers(&item);
        let mods = build_sorted_mod_rows(
            &item,
            &plan,
            item_filters.min_roll_tolerance,
            economy_snapshot,
        );
        let mut active = Self {
            item,
            raw_text,
            league,
            primary_currency,
            economy,
            waystone_dangers,
            copy_ms,
            search_ms: None,
            item_filters,
            mods,
            outcome: SearchOutcome::Searching {
                browser_url: String::new(),
            },
            travel_status: None,
        };
        let browser_url = active.build_browser_url();
        active.outcome = SearchOutcome::Searching { browser_url };
        active
    }

    /// Builds a `trade2` browser search URL reflecting the current UI toggles and min/max edits.
    #[must_use]
    pub fn build_browser_url(&self) -> String {
        trade2_browser_url_with_query(&self.league, None, Some(&self.build_request()))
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
    ItemSearch(Box<crate::item_search::ItemSearchState>),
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
    pub has_poesessid: bool,
    pub setup_dismissed: bool,
    pub chrome_host_status: Option<(String, bool)>,
    pub chrome_extension_dir: Option<std::path::PathBuf>,
    pub theme_selector: crate::theme_selector::ThemeSelectorState,
    pub league_picker: PickerState,
    pub onboarding_league_picker: PickerState,
    pub league: TextEdit,
    pub available_leagues: Vec<String>,
    pub leagues_loading: bool,
    pub economy_loading: bool,
    pub economy_status: String,
    pub poesessid: SecretInput,
    pub cf_clearance: SecretInput,
    pub cf_clearance_draft: SecretInput,
    pub editing_poesessid: bool,
    pub editing_cf_clearance: bool,
    pub user_agent: TextEdit,
    pub saved_credentials: TradeCredentials,
    pub client_txt_path: TextEdit,
    pub saved_client_txt: String,
    pub detected_client_txt: Option<String>,
    pub hotkey_hold: ShortcutRecorderState,
    pub hotkey_locked: ShortcutRecorderState,
    pub hotkey_settings: ShortcutRecorderState,
    pub hotkey_item_search: ShortcutRecorderState,
    pub hotkey_backend: String,
    pub active_hotkey_backend_label: String,
    pub restore_clipboard: bool,
    pub auto_search_mode: String,
    pub auto_search_delay_ms: u64,
    pub stat_fill_mode: String,
    pub stat_fill_percent: TextEdit,
    pub primary_currency: String,
    pub preselect_mode: String,
    pub always_select_mods: TextEdit,
    pub always_ignore_mods: TextEdit,
    pub show_wiki_link: bool,
    pub show_poe2db_link: bool,
    pub show_coe_link: bool,
    pub auto_check_updates: bool,
    pub update_status: crate::updater_worker::UpdateStatus,
    pub toasts: ToastHost,
    pending_toasts: Vec<Toast>,
    pub curl_status: Option<(String, bool)>,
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
            has_poesessid: false,
            setup_dismissed: false,
            chrome_host_status: None,
            chrome_extension_dir: None,
            theme_selector: crate::theme_selector::ThemeSelectorState::default(),
            league_picker: PickerState::default(),
            onboarding_league_picker: PickerState::default(),
            league: TextEdit::new("Standard"),
            available_leagues: Vec::new(),
            leagues_loading: false,
            economy_loading: false,
            economy_status: "Not loaded yet".to_owned(),
            poesessid: SecretInput::empty(),
            cf_clearance: SecretInput::empty(),
            cf_clearance_draft: SecretInput::empty(),
            editing_poesessid: false,
            editing_cf_clearance: false,
            user_agent: TextEdit::new(""),
            saved_credentials: TradeCredentials::default(),
            client_txt_path: TextEdit::new(""),
            saved_client_txt: String::new(),
            detected_client_txt: None,
            hotkey_hold: recorder_from_spec(Some("ctrl+d")),
            hotkey_locked: recorder_from_spec(Some("ctrl+alt+d")),
            hotkey_settings: recorder_from_spec(Some("ctrl+alt+s")),
            hotkey_item_search: recorder_from_spec(Some("ctrl+space")),
            hotkey_backend: "auto".to_owned(),
            active_hotkey_backend_label: "Initializing…".to_owned(),
            restore_clipboard: true,
            auto_search_mode: "delay".to_owned(),
            auto_search_delay_ms: 500,
            stat_fill_mode: "percent".to_owned(),
            stat_fill_percent: TextEdit::new("10"),
            primary_currency: "exalted".to_owned(),
            preselect_mode: "smart".to_owned(),
            always_select_mods: TextEdit::new(""),
            always_ignore_mods: TextEdit::new(""),
            show_wiki_link: true,
            show_poe2db_link: true,
            show_coe_link: true,
            auto_check_updates: true,
            update_status: crate::updater_worker::UpdateStatus::Idle,
            toasts: ToastHost::new(),
            pending_toasts: Vec::new(),
            curl_status: None,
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
            has_poesessid: credentials
                .poesessid
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            setup_dismissed: settings.setup_dismissed,
            chrome_host_status: None,
            chrome_extension_dir: None,
            theme_selector: crate::theme_selector::ThemeSelectorState::default(),
            league_picker: PickerState::default(),
            onboarding_league_picker: PickerState::default(),
            league: TextEdit::new(settings.league.clone()),
            available_leagues: Vec::new(),
            leagues_loading: false,
            economy_loading: false,
            economy_status: "Not loaded yet".to_owned(),
            poesessid: SecretInput::new(credentials.poesessid.clone().unwrap_or_default()),
            cf_clearance: SecretInput::new(credentials.cf_clearance.clone().unwrap_or_default()),
            cf_clearance_draft: SecretInput::empty(),
            editing_poesessid: false,
            editing_cf_clearance: false,
            user_agent: TextEdit::new(credentials.user_agent.clone()),
            saved_credentials: credentials.clone(),
            client_txt_path: TextEdit::new(initial_client_txt.clone()),
            saved_client_txt: initial_client_txt,
            detected_client_txt,
            hotkey_hold: recorder_from_spec(settings.hotkey_hold.as_deref()),
            hotkey_locked: recorder_from_spec(settings.hotkey_locked.as_deref()),
            hotkey_settings: recorder_from_spec(settings.hotkey_settings.as_deref()),
            hotkey_item_search: recorder_from_spec(settings.hotkey_item_search.as_deref()),
            hotkey_backend: settings.hotkey_backend.clone(),
            active_hotkey_backend_label,
            restore_clipboard: settings.restore_clipboard,
            auto_search_mode: settings.auto_search_mode.clone(),
            auto_search_delay_ms: settings.auto_search_delay_ms,
            stat_fill_mode: settings.stat_fill_mode.clone(),
            stat_fill_percent: TextEdit::new(settings.stat_fill_percent.to_string()),
            primary_currency: settings.primary_currency.clone(),
            preselect_mode: settings.preselect_mode.clone(),
            always_select_mods: TextEdit::new(settings.always_select_mods.clone()),
            always_ignore_mods: TextEdit::new(settings.always_ignore_mods.clone()),
            show_wiki_link: settings.show_wiki_link,
            show_poe2db_link: settings.show_poe2db_link,
            show_coe_link: settings.show_coe_link,
            auto_check_updates: settings.auto_check_updates,
            update_status: crate::updater_worker::UpdateStatus::Idle,
            toasts: ToastHost::new(),
            pending_toasts: Vec::new(),
            curl_status: None,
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

    /// Persists `POESESSID`, `cf_clearance`, and `User-Agent` immediately when modified.
    pub fn commit_credentials(&mut self) {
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
        if credentials == self.saved_credentials {
            return;
        }
        let Some(tx) = &self.worker_tx else {
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx
            .send(WorkerCommand::SaveCredentials(credentials))
            .is_err()
        {
            self.notify("Worker thread stopped", true);
        }
    }

    fn build_toast(msg: impl Into<String>, is_error: bool) -> Toast {
        if is_error {
            Toast::danger(msg).key("settings-error").duration(6.0)
        } else {
            Toast::success(msg).key("settings-status").duration(3.5)
        }
    }

    /// Pushes a bottom-right auto-dismissing toast immediately using `tx`.
    pub fn notify_tx(&mut self, msg: impl Into<String>, is_error: bool, tx: &mut rune::Tx) {
        self.toasts.push(Self::build_toast(msg, is_error), tx);
    }

    /// Queues a bottom-right auto-dismissing toast to be flushed on the next poll tick.
    pub fn notify(&mut self, msg: impl Into<String>, is_error: bool) {
        self.pending_toasts.push(Self::build_toast(msg, is_error));
        if let Some(app) = &self.app {
            app.wake();
        }
    }

    /// Drains queued toasts into the active [`ToastHost`]. Returns `true` if any were flushed.
    pub fn flush_pending_toasts(&mut self, tx: &mut rune::Tx) -> bool {
        if self.pending_toasts.is_empty() {
            return false;
        }
        let queued = std::mem::take(&mut self.pending_toasts);
        for toast in queued {
            self.toasts.push(toast, tx);
        }
        true
    }

    /// Persists the `Client.txt` log watcher path immediately when modified.
    pub fn commit_client_txt(&mut self) {
        let trimmed = self.client_txt_path.text.trim().to_owned();
        if trimmed == self.saved_client_txt {
            return;
        }
        self.saved_client_txt.clone_from(&trimmed);
        self.client_txt_path = TextEdit::new(trimmed.clone());
        self.dispatch_preferences(PreferencePatch {
            client_txt_path: Some(trimmed),
            ..PreferencePatch::default()
        });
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
        let Some(tx) = &self.worker_tx else {
            self.leagues_loading = false;
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx
            .send(WorkerCommand::FetchLeagues {
                open_picker: true,
                notify: true,
            })
            .is_err()
        {
            self.leagues_loading = false;
            self.notify("Worker thread stopped", true);
        }
    }

    /// Fetches PoE 2 leagues while keeping the setup guide open and without opening the background picker.
    pub fn request_fetch_leagues_in_guide(&mut self) {
        self.leagues_loading = true;
        let Some(tx) = &self.worker_tx else {
            self.leagues_loading = false;
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx
            .send(WorkerCommand::FetchLeagues {
                open_picker: false,
                notify: true,
            })
            .is_err()
        {
            self.leagues_loading = false;
            self.notify("Worker thread stopped", true);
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

    /// Commits the comma-separated always-select / always-ignore mod keyword lists immediately.
    pub fn commit_mod_overrides(&mut self) {
        let select_csv = self.always_select_mods.text.trim().to_owned();
        let ignore_csv = self.always_ignore_mods.text.trim().to_owned();
        self.dispatch_preferences(PreferencePatch {
            always_select_mods: Some(select_csv),
            always_ignore_mods: Some(ignore_csv),
            ..PreferencePatch::default()
        });
    }

    /// Toggles visibility of the `Wiki` link button in the popup header.
    pub fn apply_show_wiki_link(&mut self, enabled: bool) {
        self.show_wiki_link = enabled;
        self.dispatch_preferences(PreferencePatch {
            show_wiki_link: Some(enabled),
            ..PreferencePatch::default()
        });
    }

    /// Toggles visibility of the `poe2db` link button in the popup header.
    pub fn apply_show_poe2db_link(&mut self, enabled: bool) {
        self.show_poe2db_link = enabled;
        self.dispatch_preferences(PreferencePatch {
            show_poe2db_link: Some(enabled),
            ..PreferencePatch::default()
        });
    }

    /// Toggles visibility of the `CoE` link button in the popup header.
    pub fn apply_show_coe_link(&mut self, enabled: bool) {
        self.show_coe_link = enabled;
        self.dispatch_preferences(PreferencePatch {
            show_coe_link: Some(enabled),
            ..PreferencePatch::default()
        });
    }

    /// Toggles automatic GitHub release checks on daemon startup.
    pub fn apply_auto_check_updates(&mut self, enabled: bool) {
        self.auto_check_updates = enabled;
        self.dispatch_preferences(PreferencePatch {
            auto_check_updates: Some(enabled),
            ..PreferencePatch::default()
        });
    }

    /// Requests an immediate background check for newer GitHub releases.
    pub fn check_for_updates(&mut self) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(WorkerCommand::CheckUpdates);
        }
    }

    /// Downloads, verifies, and installs the available `AppImage` update.
    pub fn apply_available_update(&mut self) {
        if let crate::updater_worker::UpdateStatus::Available {
            tag,
            asset_url: Some(asset_url),
            sha256_url: Some(sha256_url),
            can_self_update: true,
            ..
        } = &self.update_status
            && let Some(tx) = &self.worker_tx
        {
            let _ = tx.send(WorkerCommand::ApplyUpdate {
                tag: tag.clone(),
                asset_url: asset_url.clone(),
                sha256_url: sha256_url.clone(),
            });
        }
    }

    /// Relaunches the newly installed binary and quits the current daemon.
    pub fn restart_after_update(&mut self) {
        if let Some(tx) = &self.worker_tx {
            let _ = tx.send(WorkerCommand::RestartAfterUpdate);
        }
    }

    pub(crate) fn dispatch_preferences(&mut self, patch: PreferencePatch) {
        let Some(tx) = &self.worker_tx else {
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx
            .send(WorkerCommand::UpdatePreferences(Box::new(patch)))
            .is_err()
        {
            self.notify("Worker thread stopped", true);
        }
    }

    /// Copies the auto-discovered `Client.txt` path into the input box and persists immediately.
    pub fn use_detected_client_txt(&mut self) {
        if let Some(path) = self.detected_client_txt.clone() {
            self.client_txt_path = TextEdit::new(path);
            self.commit_client_txt();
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
        let Some(tx) = self.worker_tx.clone() else {
            let msg = "Worker thread unavailable".to_owned();
            self.curl_status = Some((msg.clone(), true));
            self.notify(msg, true);
            return;
        };
        let msg = "Importing credentials from clipboard…".to_owned();
        self.curl_status = Some((msg.clone(), false));
        self.notify(msg, false);
        if tx
            .send(WorkerCommand::ImportCurlFromClipboard {
                retry_overlay_search: false,
            })
            .is_err()
        {
            let err = "Worker thread stopped".to_owned();
            self.curl_status = Some((err.clone(), true));
            self.notify(err, true);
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
            shortcut_spec_string(&self.hotkey_item_search),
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
            shortcut_spec_string(&self.hotkey_item_search),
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
            shortcut_spec_string(&self.hotkey_item_search),
            self.hotkey_backend.clone(),
        )
    }

    /// Applies and persists a new Item-Search global shortcut immediately.
    ///
    /// # Errors
    /// Returns [`ShortcutError::Backend`] if the background worker channel is unavailable.
    pub fn apply_hotkey_item_search(
        &mut self,
        next: Option<&Shortcut>,
    ) -> Result<(), ShortcutError> {
        self.dispatch_hotkey_update(
            shortcut_spec_string(&self.hotkey_hold),
            shortcut_spec_string(&self.hotkey_locked),
            shortcut_spec_string(&self.hotkey_settings),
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
            shortcut_spec_string(&self.hotkey_item_search),
            normalized,
        );
    }

    fn dispatch_hotkey_update(
        &mut self,
        hotkey_hold: Option<String>,
        hotkey_locked: Option<String>,
        hotkey_settings: Option<String>,
        hotkey_item_search: Option<String>,
        hotkey_backend: String,
    ) -> Result<(), ShortcutError> {
        let Some(tx) = &self.worker_tx else {
            return Err(ShortcutError::Backend("worker thread unavailable".into()));
        };
        tx.send(WorkerCommand::UpdateHotkeys {
            hotkey_hold,
            hotkey_locked,
            hotkey_settings,
            hotkey_item_search,
            hotkey_backend,
        })
        .map_err(|_| ShortcutError::Backend("worker thread stopped".into()))
    }

    /// Shows or hides the first-run Quick Start Guide and persists the choice.
    pub fn set_setup_dismissed(&mut self, dismissed: bool) {
        self.setup_dismissed = dismissed;
        self.dispatch_preferences(PreferencePatch {
            setup_dismissed: Some(dismissed),
            ..PreferencePatch::default()
        });
    }

    /// Registers the Chrome Native Messaging host manifest via the background worker.
    pub fn install_chrome_host(&mut self) {
        let Some(tx) = &self.worker_tx else {
            self.chrome_host_status = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx.send(WorkerCommand::InstallChromeHost).is_err() {
            self.chrome_host_status = Some(("Worker thread stopped".into(), true));
        }
    }

    /// Opens the discovered local `extensions/chrome-sync` folder in the OS file manager.
    pub fn open_chrome_extension_folder(&mut self) {
        let Some(dir) = self.chrome_extension_dir.clone() else {
            self.notify("Extension folder not found on disk.", true);
            return;
        };
        let Some(tx) = &self.worker_tx else {
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx.send(WorkerCommand::OpenFolder(dir)).is_err() {
            self.notify("Worker thread stopped", true);
        }
    }

    /// Copies text to the clipboard via the worker thread and updates the status callout.
    pub fn copy_text(&mut self, text: String, confirmation: &'static str) {
        let Some(tx) = &self.worker_tx else {
            self.notify("Worker thread unavailable", true);
            return;
        };
        if tx.send(WorkerCommand::CopyText(text)).is_ok() {
            self.notify(confirmation, false);
        } else {
            self.notify("Worker thread stopped", true);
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
    pub show_wiki_link: bool,
    pub show_poe2db_link: bool,
    pub show_coe_link: bool,
    pub dark: bool,
    pub theme: String,
    pub popup_height: f32,
    pub popup_rect: bargain_platform::OverlayRect,
    pub worker_tx: Sender<WorkerCommand>,
    pub app: Option<AppHandle<AppState>>,
    pub overlay: Option<OverlayHandle<Self>>,
    #[cfg(windows)]
    pub windows_outside: Option<bargain_platform::WindowsOutsideWatcher>,
    pub recent_whisper: Option<WhisperNotice>,
    pub economy_snapshot: Option<Arc<EconomySnapshot>>,
    pub economy_loading: bool,
    pub icons: crate::icon_cache::IconStore,
}

impl OverlayState {
    /// Creates the initial hidden overlay state.
    #[must_use]
    pub fn new(app: Option<AppHandle<AppState>>, worker_tx: Sender<WorkerCommand>) -> Self {
        Self {
            phase: PriceCheckPhase::Hidden,
            request_seq: 0,
            keys_active: false,
            hold_active: false,
            hold_pinned: false,
            has_poesessid: false,
            show_wiki_link: true,
            show_poe2db_link: true,
            show_coe_link: true,
            dark: true,
            theme: String::new(),
            popup_height: crate::worker::OVERLAY_HEIGHT,
            popup_rect: bargain_platform::OverlayRect {
                x: 120.0,
                y: 80.0,
                width: crate::worker::OVERLAY_WIDTH,
                height: crate::worker::OVERLAY_HEIGHT,
            },
            worker_tx,
            app,
            overlay: None,
            #[cfg(windows)]
            windows_outside: None,
            recent_whisper: None,
            economy_snapshot: None,
            economy_loading: false,
            icons: crate::icon_cache::IconStore::new(),
        }
    }

    /// Updates the tracked overlay rectangle and cached logical height together.
    pub fn set_popup_rect(&mut self, rect: bargain_platform::OverlayRect) {
        self.popup_rect = rect;
        self.popup_height = rect.height;
    }

    /// Returns a mutable reference to the quick Item Search query input when open.
    pub fn item_search_query_mut(&mut self) -> Option<&mut TextEdit> {
        if let PriceCheckPhase::ItemSearch(search) = &mut self.phase {
            return Some(&mut search.query);
        }
        None
    }

    /// Updates the active category filter inside the quick Item Search popup.
    pub fn set_item_search_category(&mut self, category: Option<String>) {
        let urls = if let PriceCheckPhase::ItemSearch(search) = &mut self.phase {
            search.category_filter = category;
            self.economy_snapshot.as_deref().map(|snap| {
                let matches = crate::item_search::search_economy_entries(
                    snap,
                    &search.query.text,
                    search.category_filter.as_deref(),
                    40,
                );
                crate::icon_cache::entry_icon_urls(matches)
            })
        } else {
            None
        };
        if let Some(urls) = urls {
            crate::icon_cache::request_icons(self, urls);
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
        #[cfg(windows)]
        if let Some(watcher) = &self.windows_outside {
            watcher.set_active(true);
        }
    }

    /// Disables the fullscreen outside-press catcher (used for auto-dismissing mini-toasts).
    pub fn disable_outside(&self) {
        if let Some(handle) = &self.overlay {
            handle.set_outside(None);
        }
        #[cfg(windows)]
        if let Some(watcher) = &self.windows_outside {
            watcher.set_active(false);
        }
    }

    /// Releases keyboard focus if held, cancels any pending delayed search, and hides the overlay.
    pub fn dismiss(&mut self) {
        let old_seq = self.request_seq;
        self.request_seq = next_request_seq();
        let _ = self
            .worker_tx
            .send(WorkerCommand::CancelPendingSearch(old_seq));
        self.disable_outside();
        if let Some(handle) = &self.overlay {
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
        let _ = self
            .worker_tx
            .send(WorkerCommand::CancelPendingSearch(self.request_seq));
        if let PriceCheckPhase::Active(active) = &mut self.phase
            && matches!(active.outcome, SearchOutcome::Waiting { .. })
        {
            let browser_url = active.build_browser_url();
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
        active.item_filters.field_mut(kind)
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

    /// Opens the current item's live-built `trade2` search query in the user's browser.
    pub fn open_in_browser(&mut self, tx: &mut rune::Tx) {
        if let PriceCheckPhase::Active(active) = &self.phase {
            let url = active.build_browser_url();
            crate::theme::safe_open_url(tx, &url);
        }
    }

    /// Dispatches a fresh `trade2` search from current filters while keeping `Escape` responsive.
    pub fn trigger_research(&mut self) {
        self.pin_overlay();
        let next_seq = next_request_seq();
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
