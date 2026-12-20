//! Explicit state machine types for the `bargain_poe2` overlay popup and settings window.

use std::sync::mpsc::Sender;

use anomaly_rune_ui::{PickerOption, PickerState, ShortcutRecorderState};
use bargain_parser::{
    ModifierOrigin, ParsedItem, ParsedModifier, parse_item_default, suggest_min_value,
};
use bargain_platform::{AppSettings, normalize_hotkey_backend, normalize_listing_status};
use bargain_trade::{
    PriceCheckResult, PriceDistribution, TradeCredentials, TradeListing,
    trade2_browser_url_with_query,
};
use rune::{
    AppHandle, OverlayHandle, SecretInput, SecretVisibility, Shortcut, ShortcutError, TextEdit,
};

use crate::query_builder::{ItemFilterSpec, ModFilterSpec, build_search_request_with_filters};
use crate::theme::format_amount;
use crate::worker::{TriggerSource, WorkerCommand};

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
+84% increased Evasion and Energy Shield
+112 to maximum Life
+38% to Cold Resistance
+29% to Chaos Resistance";

/// Interactive modifier filter row displayed inside the price-check popup.
pub struct ModFilterRow {
    pub stat_id: Option<String>,
    pub origin: ModifierOrigin,
    pub text: String,
    pub enabled: bool,
    pub min_edit: TextEdit,
    pub max_edit: TextEdit,
}

impl ModFilterRow {
    /// Builds a filter row from a parsed modifier, pre-filling `min` using `tolerance`.
    #[must_use]
    pub fn from_parsed(modifier: &ParsedModifier, tolerance: f64) -> Self {
        let min_text = modifier
            .values
            .first()
            .map(|v| format_amount(suggest_min_value(v.value, tolerance)))
            .unwrap_or_default();
        Self {
            stat_id: modifier.stat_id.clone(),
            origin: modifier.origin,
            text: modifier.text.clone(),
            enabled: modifier.stat_id.is_some(),
            min_edit: TextEdit::new(min_text),
            max_edit: TextEdit::new(""),
        }
    }

    fn to_spec(&self) -> Option<ModFilterSpec> {
        let id = self.stat_id.as_ref()?;
        Some(ModFilterSpec {
            stat_id: id.clone(),
            enabled: self.enabled,
            min: parse_optional_f64(&self.min_edit.text),
            max: parse_optional_f64(&self.max_edit.text),
        })
    }
}

/// Ordered `trade2` status modes cycled by the overlay pill and Settings segmented control.
pub const LISTING_STATUSES: &[(&str, &str)] = &[
    ("securable", "Instant"),
    ("available", "All Online"),
    ("online", "Online"),
    ("any", "Any"),
];

/// Returns the short UI label for a `trade2` listing status code.
#[must_use]
pub fn listing_status_label(status: &str) -> &'static str {
    match status {
        "available" => "All Online",
        "online" => "Online",
        "any" => "Any",
        _ => "Instant",
    }
}

/// Returns the segmented control index for a `trade2` listing status code.
#[must_use]
pub fn listing_status_index(status: &str) -> usize {
    match status {
        "available" => 1,
        "online" => 2,
        "any" => 3,
        _ => 0,
    }
}

/// Returns the `trade2` status code for a segmented control index.
#[must_use]
pub fn listing_status_from_index(index: usize) -> &'static str {
    match index {
        1 => "available",
        2 => "online",
        3 => "any",
        _ => "securable",
    }
}

/// Returns the segmented control index for a global shortcut backend mode.
#[must_use]
pub fn hotkey_backend_index(raw: &str) -> usize {
    match raw {
        "portal" => 1,
        "manual" => 2,
        _ => 0,
    }
}

/// Returns the global shortcut backend mode string for a segmented control index.
#[must_use]
pub fn hotkey_backend_from_index(index: usize) -> &'static str {
    match index {
        1 => "portal",
        2 => "manual",
        _ => "auto",
    }
}

fn recorder_from_spec(spec: Option<&str>) -> ShortcutRecorderState {
    ShortcutRecorderState::new(spec.and_then(|raw| raw.parse::<Shortcut>().ok()))
}

fn shortcut_spec_string(state: &ShortcutRecorderState) -> Option<String> {
    state.shortcut().map(ToString::to_string)
}

/// Toggleable item-level filters shown above the modifier list.
#[allow(
    clippy::struct_excessive_bools,
    reason = "four independent orthogonal toggle pills in the price-check header"
)]
#[derive(Clone, Debug, PartialEq)]
pub struct ItemFilterToggles {
    pub listing_status: String,
    pub match_base_type: bool,
    pub match_ilvl: bool,
    pub match_defences_or_dps: bool,
    pub match_corrupted: bool,
    pub min_roll_tolerance: f64,
}

impl ItemFilterToggles {
    /// Picks conservative default toggles for a freshly copied PoE 2 item.
    #[must_use]
    pub fn for_item(item: &ParsedItem, tolerance: f64, listing_status: &str) -> Self {
        let tol = if tolerance.is_finite() {
            tolerance.clamp(0.5, 1.0)
        } else {
            0.9
        };
        Self {
            listing_status: normalize_listing_status(listing_status).to_owned(),
            match_base_type: matches!(
                item.rarity,
                Some(
                    bargain_parser::Rarity::Unique
                        | bargain_parser::Rarity::Normal
                        | bargain_parser::Rarity::Currency
                        | bargain_parser::Rarity::Gem
                )
            ),
            match_ilvl: item.item_level.is_some(),
            match_defences_or_dps: item.weapon.total_dps().is_some()
                || item.armour.armour.is_some()
                || item.armour.evasion.is_some()
                || item.armour.energy_shield.is_some()
                || item.armour.spirit.is_some(),
            match_corrupted: item.flags.corrupted,
            min_roll_tolerance: tol,
        }
    }

    #[must_use]
    pub fn to_spec(&self) -> ItemFilterSpec {
        ItemFilterSpec {
            listing_status: self.listing_status.clone(),
            match_base_type: self.match_base_type,
            match_ilvl: self.match_ilvl,
            match_defences_or_dps: self.match_defences_or_dps,
            match_corrupted: self.match_corrupted,
            min_roll_tolerance: self.min_roll_tolerance,
        }
    }
}

/// Live search outcome for the currently inspected item.
#[derive(Clone, Debug)]
pub enum SearchOutcome {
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
            Self::Searching { browser_url }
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
    pub league: String,
    pub target_label: String,
    pub copy_ms: u128,
    pub search_ms: Option<u128>,
    pub item_filters: ItemFilterToggles,
    pub mods: Vec<ModFilterRow>,
    pub outcome: SearchOutcome,
}

impl ActiveCheck {
    /// Initializes an active check with pre-populated mod filters and `Searching` status.
    #[must_use]
    pub fn new(
        item: ParsedItem,
        league: String,
        target_label: String,
        copy_ms: u128,
        tolerance: f64,
        listing_status: &str,
    ) -> Self {
        let item_filters = ItemFilterToggles::for_item(&item, tolerance, listing_status);
        let mods = item
            .modifiers
            .iter()
            .map(|m| ModFilterRow::from_parsed(m, item_filters.min_roll_tolerance))
            .collect();
        let mut active = Self {
            item,
            league,
            target_label,
            copy_ms,
            search_ms: None,
            item_filters,
            mods,
            outcome: SearchOutcome::Searching {
                browser_url: String::new(),
            },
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
        build_search_request_with_filters(&self.item, &self.item_filters.to_spec(), &specs)
    }
}

/// Explicit state machine phase for the Wayland layer-shell price-check popup.
pub enum PriceCheckPhase {
    Hidden,
    Copying { source: TriggerSource },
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
    pub league_picker: PickerState,
    pub league: TextEdit,
    pub available_leagues: Vec<String>,
    pub leagues_loading: bool,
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
    pub min_roll_tolerance: TextEdit,
    pub status_message: Option<(String, bool)>,
    pub curl_status: Option<(String, bool)>,
    pub saving: bool,
    pub max_fetch_listings: usize,
    pub listing_status: String,
    pub current_zone: Option<String>,
    pub recent_whispers: Vec<WhisperNotice>,
}

impl AppState {
    /// Non-capturing default placeholder required by `AppSpec::new` before `.init(...)` runs.
    #[must_use]
    pub fn placeholder() -> Self {
        Self {
            worker_tx: None,
            app: None,
            dark: true,
            league_picker: PickerState::default(),
            league: TextEdit::new("Standard"),
            available_leagues: Vec::new(),
            leagues_loading: false,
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
            min_roll_tolerance: TextEdit::new("90"),
            status_message: None,
            curl_status: None,
            saving: false,
            max_fetch_listings: 20,
            listing_status: "securable".to_owned(),
            current_zone: None,
            recent_whispers: Vec::new(),
        }
    }

    /// Constructs Settings state pre-populated from disk and Steam discovery.
    #[must_use]
    pub fn new(
        worker_tx: Sender<WorkerCommand>,
        settings: &AppSettings,
        credentials: &TradeCredentials,
        detected_client_txt: Option<String>,
        active_hotkey_backend_label: String,
    ) -> Self {
        let pct = (settings.min_roll_tolerance * 100.0).round();
        let initial_client_txt = settings
            .client_txt_path
            .clone()
            .or_else(|| detected_client_txt.clone())
            .unwrap_or_default();

        Self {
            worker_tx: Some(worker_tx),
            app: None,
            dark: true,
            league_picker: PickerState::default(),
            league: TextEdit::new(settings.league.clone()),
            available_leagues: Vec::new(),
            leagues_loading: false,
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
            min_roll_tolerance: TextEdit::new(format!("{pct:.0}")),
            status_message: None,
            curl_status: None,
            saving: false,
            max_fetch_listings: settings.max_fetch_listings,
            listing_status: settings.listing_status.clone(),
            current_zone: None,
            recent_whispers: Vec::new(),
        }
    }

    /// Validates form fields and dispatches persistence + client reload to the worker thread.
    pub fn submit_save(&mut self) {
        let raw_tol = self.min_roll_tolerance.text.trim();
        let tolerance = match raw_tol.parse::<f64>() {
            Ok(pct) if pct.is_finite() => (pct / 100.0).clamp(0.5, 1.0),
            _ => 0.9,
        };

        let settings = AppSettings {
            league: self.league.text.clone(),
            hotkey_hold: shortcut_spec_string(&self.hotkey_hold),
            hotkey_locked: shortcut_spec_string(&self.hotkey_locked),
            hotkey_settings: shortcut_spec_string(&self.hotkey_settings),
            hotkey_backend: self.hotkey_backend.clone(),
            client_txt_path: Some(self.client_txt_path.text.clone()),
            restore_clipboard: self.restore_clipboard,
            min_roll_tolerance: tolerance,
            max_fetch_listings: self.max_fetch_listings,
            listing_status: self.listing_status.clone(),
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
        let pct = (settings.min_roll_tolerance * 100.0).round();
        self.min_roll_tolerance = TextEdit::new(format!("{pct:.0}"));
        self.saving = true;
        self.status_message = Some(("Saving settings…".into(), false));

        let Some(tx) = &self.worker_tx else {
            self.saving = false;
            self.status_message = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx
            .send(WorkerCommand::SaveSettings {
                settings,
                credentials,
            })
            .is_err()
        {
            self.saving = false;
            self.status_message = Some(("Worker thread stopped".into(), true));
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
        self.dispatch_preferences(Some(trimmed.to_owned()), None, None);
    }

    /// Commits the manually typed league name immediately (e.g. on pressing Enter).
    pub fn commit_league_input(&mut self) {
        let trimmed = self.league.text.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        self.league = TextEdit::new(trimmed.clone());
        self.dispatch_preferences(Some(trimmed), None, None);
    }

    /// Updates and immediately persists the default `trade2` listing status filter.
    pub fn apply_listing_status(&mut self, status: &str) {
        let normalized = normalize_listing_status(status).to_owned();
        self.listing_status.clone_from(&normalized);
        self.dispatch_preferences(None, Some(normalized), None);
    }

    /// Updates and immediately persists clipboard restoration after `Ctrl+C`.
    pub fn apply_restore_clipboard(&mut self, enabled: bool) {
        self.restore_clipboard = enabled;
        self.dispatch_preferences(None, None, Some(enabled));
    }

    fn dispatch_preferences(
        &mut self,
        league: Option<String>,
        listing_status: Option<String>,
        restore_clipboard: Option<bool>,
    ) {
        let Some(tx) = &self.worker_tx else {
            self.status_message = Some(("Worker thread unavailable".into(), true));
            return;
        };
        if tx
            .send(WorkerCommand::UpdatePreferences {
                league,
                listing_status,
                restore_clipboard,
            })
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
    reason = "three independent overlay flags: keyboard grab active, hold-to-peek active, user-pinned"
)]
pub struct OverlayState {
    pub phase: PriceCheckPhase,
    pub request_seq: u64,
    pub keys_active: bool,
    pub hold_active: bool,
    pub hold_pinned: bool,
    pub worker_tx: Sender<WorkerCommand>,
    pub app: AppHandle<AppState>,
    pub overlay: Option<OverlayHandle<Self>>,
    pub recent_whisper: Option<WhisperNotice>,
}

impl OverlayState {
    /// Creates the initial hidden overlay state.
    #[must_use]
    pub const fn new(app: AppHandle<AppState>, worker_tx: Sender<WorkerCommand>) -> Self {
        Self {
            phase: PriceCheckPhase::Hidden,
            request_seq: 0,
            keys_active: false,
            hold_active: false,
            hold_pinned: false,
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
    }

    /// Dismisses a Hold-to-Peek overlay on key release unless the user pinned it.
    pub fn release_hold(&mut self) -> bool {
        if !self.hold_active {
            return false;
        }
        self.hold_active = false;
        if self.hold_pinned {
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

    /// Releases keyboard focus if held and hides the overlay surface.
    pub fn dismiss(&mut self) {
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
        if let Some(handle) = &self.overlay {
            handle.request_keys();
            self.keys_active = true;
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
        self.app.open();
    }

    /// Toggles a modifier row's filter checkbox when it has a resolved stat ID.
    pub fn toggle_mod(&mut self, index: usize) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase
            && let Some(row) = active.mods.get_mut(index)
            && row.stat_id.is_some()
        {
            row.enabled = !row.enabled;
        }
    }

    pub fn toggle_base_type(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_base_type = !active.item_filters.match_base_type;
        }
    }

    pub fn toggle_ilvl(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_ilvl = !active.item_filters.match_ilvl;
        }
    }

    pub fn toggle_defences(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_defences_or_dps = !active.item_filters.match_defences_or_dps;
        }
    }

    pub fn toggle_corrupted(&mut self) {
        self.pin_overlay();
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.item_filters.match_corrupted = !active.item_filters.match_corrupted;
        }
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

    /// Releases keyboard grab and dispatches a fresh `trade2` search from current filters.
    pub fn trigger_research(&mut self) {
        self.pin_overlay();
        self.release_keys();
        let next_seq = self.request_seq.wrapping_add(1);
        let (league, request) = match &self.phase {
            PriceCheckPhase::Active(active) => (active.league.clone(), active.build_request()),
            _ => return,
        };
        let browser_url = trade2_browser_url_with_query(&league, None, Some(&request));
        self.request_seq = next_seq;
        if let PriceCheckPhase::Active(active) = &mut self.phase {
            active.search_ms = None;
            active.outcome = SearchOutcome::Searching { browser_url };
        }
        let _ = self.worker_tx.send(WorkerCommand::SearchItem {
            seq: next_seq,
            league,
            request: Box::new(request),
        });
    }
}

/// Parses an optional numeric filter input, ignoring empty or non-finite values.
#[must_use]
pub fn parse_optional_f64(raw: &str) -> Option<f64> {
    let trimmed = raw.trim().replace(',', ".");
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Builds an offline demo [`ActiveCheck`] using a realistic PoE 2 rare item and listings.
#[must_use]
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
        league.to_owned(),
        "Demo (offline preview)".into(),
        38,
        0.9,
        listing_status,
    );
    let browser_url = trade2_browser_url_with_query(league, None, Some(&active.build_request()));
    active.search_ms = Some(184);
    active.outcome = SearchOutcome::Results(PriceCheckResult {
        query_id: "demo-preview".into(),
        total: 42,
        browser_url,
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
                indexed: Some("2026-04-18T14:12:00Z".into()),
                listed_times: 1,
            },
            TradeListing {
                id: "l2".into(),
                account_name: "SableWarden".into(),
                amount: 20.0,
                currency: "exalted".into(),
                indexed: Some("2026-04-18T13:55:00Z".into()),
                listed_times: 2,
            },
            TradeListing {
                id: "l3".into(),
                account_name: "IronVault".into(),
                amount: 25.0,
                currency: "exalted".into(),
                indexed: Some("2026-04-18T13:18:00Z".into()),
                listed_times: 1,
            },
            TradeListing {
                id: "l4".into(),
                account_name: "VesperTrade".into(),
                amount: 31.0,
                currency: "exalted".into(),
                indexed: Some("2026-04-18T12:40:00Z".into()),
                listed_times: 1,
            },
            TradeListing {
                id: "l5".into(),
                account_name: "DuskRunner".into(),
                amount: 40.0,
                currency: "exalted".into(),
                indexed: Some("2026-04-18T11:09:00Z".into()),
                listed_times: 1,
            },
            TradeListing {
                id: "l6".into(),
                account_name: "AmberRelic".into(),
                amount: 65.0,
                currency: "exalted".into(),
                indexed: Some("2026-04-18T09:30:00Z".into()),
                listed_times: 3,
            },
        ],
    });
    active
}
