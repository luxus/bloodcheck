//! Safe Rust wrapper around the Linux Blood `bargain_core` parser FFI staticlib.

use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use crate::anointments::EMOTION_NAMES;
use crate::client_txt::ClientLogEvent;
use crate::model::{ItemCategory, ModValue, ModifierOrigin, ParseError, ParsedItem};
use crate::preselect::{PreselectMode, PreselectOverrides, PreselectPlan, PseudoModCandidate};
use crate::stats::StatMatch;

unsafe extern "C" {
    fn blood_thread_enter() -> i32;
    fn blood_thread_leave();
    fn bargain_blood_stats_open(
        stats_json_ptr: *const u8,
        stats_json_len: usize,
        aliases_json_ptr: *const u8,
        aliases_json_len: usize,
        out_count: *mut u64,
    ) -> u64;
    fn bargain_blood_stats_close(handle: u64) -> i32;
    fn bargain_blood_anointment_open(json_ptr: *const u8, json_len: usize) -> u64;
    fn bargain_blood_decode_anointment(
        handle: u64,
        text_ptr: *const u8,
        text_len: usize,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_match_mod(
        handle: u64,
        line_ptr: *const u8,
        line_len: usize,
        origin_code: i32,
        cat_code: i32,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_extract_template(
        line_ptr: *const u8,
        line_len: usize,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_parse_item(
        handle: u64,
        input_ptr: *const u8,
        input_len: usize,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_aggregate_pseudos(
        item_json_ptr: *const u8,
        item_json_len: usize,
        preselect: i32,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_preselect_plan(
        item_json_ptr: *const u8,
        item_json_len: usize,
        mode_code: i32,
        inc_csv_ptr: *const u8,
        inc_csv_len: usize,
        ign_csv_ptr: *const u8,
        ign_csv_len: usize,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_parse_client_log(
        line_ptr: *const u8,
        line_len: usize,
        out_ptr: *mut u8,
        out_len: usize,
        out_needed: *mut u64,
    ) -> i32;
    fn bargain_blood_suggest_min_value(
        is_unique: i32,
        value: f64,
        tolerance: f64,
        has_min: i32,
        min_bound: f64,
        has_max: i32,
        max_bound: f64,
    ) -> f64;
    fn bargain_blood_is_negative_better(text_ptr: *const u8, text_len: usize, value: f64) -> i32;
}

struct ThreadGuard;

impl ThreadGuard {
    fn enter() -> Self {
        // SAFETY: `blood_thread_enter` registers the calling OS thread with the Blood runtime
        // once per thread; the matching `blood_thread_leave` runs when the TLS guard drops.
        unsafe {
            let _ = blood_thread_enter();
        }
        Self
    }
}

impl Drop for ThreadGuard {
    fn drop(&mut self) {
        // SAFETY: Matches the prior `blood_thread_enter` call on this thread before thread exit.
        unsafe {
            blood_thread_leave();
        }
    }
}

fn ensure_blood_thread() {
    thread_local! {
        static GUARD: ThreadGuard = ThreadGuard::enter();
    }
    GUARD.with(|_| {});
}

fn slice_ptr(bytes: &[u8]) -> (*const u8, usize) {
    if bytes.is_empty() {
        (std::ptr::null(), 0)
    } else {
        (bytes.as_ptr(), bytes.len())
    }
}

fn call_json_buf<F>(initial_cap: usize, mut call: F) -> Result<Option<Vec<u8>>, i32>
where
    F: FnMut(*mut u8, usize, *mut u64) -> i32,
{
    let mut buf = vec![0u8; initial_cap.max(256)];
    let mut needed: u64 = 0;
    let rc = call(buf.as_mut_ptr(), buf.len(), &raw mut needed);
    match rc {
        1 => {
            let len = usize::try_from(needed).map_err(|_| -3)?;
            buf.truncate(len);
            Ok(Some(buf))
        }
        2 => {
            let cap = usize::try_from(needed).map_err(|_| -3)?.max(1);
            buf.resize(cap, 0);
            needed = 0;
            let retry_rc = call(buf.as_mut_ptr(), buf.len(), &raw mut needed);
            match retry_rc {
                1 => {
                    let len = usize::try_from(needed).map_err(|_| -3)?;
                    buf.truncate(len);
                    Ok(Some(buf))
                }
                0 => Ok(None),
                other => Err(other),
            }
        }
        0 => Ok(None),
        other => Err(other),
    }
}

const fn origin_code(origin: ModifierOrigin) -> i32 {
    match origin {
        ModifierOrigin::Implicit => 0,
        ModifierOrigin::Explicit => 1,
        ModifierOrigin::Prefix => 2,
        ModifierOrigin::Suffix => 3,
        ModifierOrigin::Enchant => 4,
        ModifierOrigin::Rune => 5,
        ModifierOrigin::Fractured => 6,
        ModifierOrigin::Desecrated => 7,
        ModifierOrigin::Crafted => 8,
        ModifierOrigin::Mutated => 9,
        ModifierOrigin::Corrupted => 10,
        ModifierOrigin::Pseudo => 11,
    }
}

const fn cat_code(category: Option<ItemCategory>) -> i32 {
    match category {
        None => -1,
        Some(ItemCategory::BodyArmour) => 0,
        Some(ItemCategory::Helmet) => 1,
        Some(ItemCategory::Gloves) => 2,
        Some(ItemCategory::Boots) => 3,
        Some(ItemCategory::TowerShield) => 4,
        Some(ItemCategory::Targe) => 5,
        Some(ItemCategory::CrestShield) => 6,
        Some(ItemCategory::Buckler) => 7,
        Some(ItemCategory::Focus) => 8,
        Some(ItemCategory::Quiver) => 9,
        Some(ItemCategory::Bow) => 10,
        Some(ItemCategory::Crossbow) => 11,
        Some(ItemCategory::OneHandedMace) => 12,
        Some(ItemCategory::TwoHandedMace) => 13,
        Some(ItemCategory::Quarterstaff) => 14,
        Some(ItemCategory::Spear) => 15,
        Some(ItemCategory::Flail) => 16,
        Some(ItemCategory::OneHandedSword) => 17,
        Some(ItemCategory::TwoHandedSword) => 18,
        Some(ItemCategory::OneHandedAxe) => 19,
        Some(ItemCategory::TwoHandedAxe) => 20,
        Some(ItemCategory::Claw) => 21,
        Some(ItemCategory::Dagger) => 22,
        Some(ItemCategory::Wand) => 23,
        Some(ItemCategory::Staff) => 24,
        Some(ItemCategory::Sceptre) => 25,
        Some(ItemCategory::Talisman) => 26,
        Some(ItemCategory::Amulet) => 27,
        Some(ItemCategory::Ring) => 28,
        Some(ItemCategory::Belt) => 29,
        Some(ItemCategory::Jewel) => 30,
        Some(ItemCategory::Flask) => 31,
        Some(ItemCategory::Charm) => 32,
        Some(ItemCategory::Waystone) => 33,
        Some(ItemCategory::Tablet) => 34,
        Some(ItemCategory::MapFragment) => 35,
        Some(ItemCategory::SkillGem) => 36,
        Some(ItemCategory::SupportGem) => 37,
        Some(ItemCategory::MetaGem) => 38,
        Some(ItemCategory::Currency) => 39,
        Some(ItemCategory::Rune) => 40,
        Some(ItemCategory::SoulCore) => 41,
        Some(ItemCategory::Unknown) => 42,
    }
}

const fn mode_code(mode: PreselectMode) -> i32 {
    match mode {
        PreselectMode::Smart => 0,
        PreselectMode::All => 1,
        PreselectMode::None => 2,
    }
}

fn lock_handle(handle: &Mutex<u64>) -> MutexGuard<'_, u64> {
    handle.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Opaque handle to a Blood-owned `StatDatabase` boxed via `std.hot.try_box_new_shared`.
///
/// `std.hot` shared boxes grant exclusive one-thread-at-a-time leases (`try_with_box` returns
/// `None` under contention), so a `Mutex` serializes concurrent callers cleanly.
#[derive(Debug)]
pub(crate) struct BloodStatsHandle {
    handle: Mutex<u64>,
    template_count: usize,
}

impl BloodStatsHandle {
    pub(crate) const fn template_count(&self) -> usize {
        self.template_count
    }
}

impl Drop for BloodStatsHandle {
    fn drop(&mut self) {
        let mut h = lock_handle(&self.handle);
        if *h != 0 {
            ensure_blood_thread();
            // SAFETY: `*h` was returned by `bargain_blood_stats_open` and is dropped once
            // when the owning `Arc<BloodStatsHandle>` reaches zero references.
            unsafe {
                let _ = bargain_blood_stats_close(*h);
            }
            *h = 0;
        }
    }
}

pub(crate) fn open_stats_db(
    stats_json: &str,
    aliases_json: &str,
) -> Result<BloodStatsHandle, ParseError> {
    ensure_blood_thread();
    let (s_ptr, s_len) = slice_ptr(stats_json.as_bytes());
    let (a_ptr, a_len) = slice_ptr(aliases_json.as_bytes());
    let mut count: u64 = 0;
    // SAFETY: Both input slices are valid read-only buffers (or `(null, 0)` when empty) and
    // `count` is exclusively borrowed for the duration of this synchronous FFI call.
    let handle = unsafe { bargain_blood_stats_open(s_ptr, s_len, a_ptr, a_len, &raw mut count) };
    if handle == 0 {
        return Err(ParseError::InvalidStatsJson(
            "Blood engine failed to parse trade2 stats JSON".to_owned(),
        ));
    }
    let template_count = usize::try_from(count).map_err(|_| {
        ParseError::InvalidStatsJson("Blood stats template count overflow".to_owned())
    })?;
    Ok(BloodStatsHandle {
        handle: Mutex::new(handle),
        template_count,
    })
}

pub(crate) fn empty_stats_handle() -> Option<&'static BloodStatsHandle> {
    static EMPTY: OnceLock<Option<BloodStatsHandle>> = OnceLock::new();
    EMPTY
        .get_or_init(|| open_stats_db(r#"{"result":[]}"#, "[]").ok())
        .as_ref()
}

pub(crate) fn match_mod(
    handle: &BloodStatsHandle,
    raw_line: &str,
    origin: ModifierOrigin,
    category: Option<ItemCategory>,
) -> Option<StatMatch> {
    ensure_blood_thread();
    let (line_ptr, line_len) = slice_ptr(raw_line.as_bytes());
    let o_code = origin_code(origin);
    let c_code = cat_code(category);
    let h = lock_handle(&handle.handle);
    if *h == 0 {
        return None;
    }
    let buf = call_json_buf(512, |out_ptr, out_len, out_needed| {
        // SAFETY: `line_ptr`/`line_len` reference valid immutable bytes (or null/0) and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe {
            bargain_blood_match_mod(
                *h, line_ptr, line_len, o_code, c_code, out_ptr, out_len, out_needed,
            )
        }
    })
    .ok()??;
    drop(h);
    serde_json::from_slice(&buf).ok()
}

pub(crate) fn extract_template(raw_line: &str) -> (String, Vec<ModValue>, bool) {
    ensure_blood_thread();
    let (line_ptr, line_len) = slice_ptr(raw_line.as_bytes());
    let Ok(Some(buf)) = call_json_buf(256, |out_ptr, out_len, out_needed| {
        // SAFETY: `line_ptr`/`line_len` reference valid immutable bytes (or null/0) and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe { bargain_blood_extract_template(line_ptr, line_len, out_ptr, out_len, out_needed) }
    }) else {
        return (String::new(), Vec::new(), false);
    };
    serde_json::from_slice(&buf).unwrap_or_default()
}

pub(crate) fn parse_item(input: &str, handle: &BloodStatsHandle) -> Result<ParsedItem, ParseError> {
    ensure_blood_thread();
    let (in_ptr, in_len) = slice_ptr(input.as_bytes());
    let h = lock_handle(&handle.handle);
    if *h == 0 {
        return Err(ParseError::MissingHeader);
    }
    let buf = call_json_buf(2048, |out_ptr, out_len, out_needed| {
        // SAFETY: `in_ptr`/`in_len` reference valid immutable bytes (or null/0) and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe { bargain_blood_parse_item(*h, in_ptr, in_len, out_ptr, out_len, out_needed) }
    })
    .map_err(|code| match code {
        -1 => ParseError::EmptyInput,
        _ => ParseError::MissingHeader,
    })?
    .ok_or(ParseError::MissingHeader)?;
    drop(h);
    serde_json::from_slice(&buf).map_err(|_| ParseError::MissingHeader)
}

pub(crate) fn aggregate_pseudos(
    item: &ParsedItem,
    preselect: bool,
) -> (Vec<PseudoModCandidate>, Vec<bool>) {
    ensure_blood_thread();
    let Ok(item_json) = serde_json::to_vec(item) else {
        return (Vec::new(), vec![false; item.modifiers.len()]);
    };
    let (json_ptr, json_len) = slice_ptr(&item_json);
    let preselect_flag = i32::from(preselect);
    let Ok(Some(buf)) = call_json_buf(512, |out_ptr, out_len, out_needed| {
        // SAFETY: `json_ptr`/`json_len` reference valid immutable JSON bytes and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe {
            bargain_blood_aggregate_pseudos(
                json_ptr,
                json_len,
                preselect_flag,
                out_ptr,
                out_len,
                out_needed,
            )
        }
    }) else {
        return (Vec::new(), vec![false; item.modifiers.len()]);
    };
    serde_json::from_slice(&buf).unwrap_or_else(|_| (Vec::new(), vec![false; item.modifiers.len()]))
}

pub(crate) fn preselect_plan(
    item: &ParsedItem,
    mode: PreselectMode,
    overrides: &PreselectOverrides,
) -> PreselectPlan {
    ensure_blood_thread();
    let fallback = || PreselectPlan {
        selected_indices: vec![false; item.modifiers.len()],
        pseudo_mods: Vec::new(),
        preselect_ilvl: false,
    };
    let Ok(item_json) = serde_json::to_vec(item) else {
        return fallback();
    };
    let inc_csv = overrides.always_include.join(",");
    let ign_csv = overrides.always_ignore.join(",");
    let (json_ptr, json_len) = slice_ptr(&item_json);
    let (inc_ptr, inc_len) = slice_ptr(inc_csv.as_bytes());
    let (ign_ptr, ign_len) = slice_ptr(ign_csv.as_bytes());
    let m_code = mode_code(mode);
    let Ok(Some(buf)) = call_json_buf(512, |out_ptr, out_len, out_needed| {
        // SAFETY: All input slices are valid immutable buffers (or null/0 when empty) and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe {
            bargain_blood_preselect_plan(
                json_ptr, json_len, m_code, inc_ptr, inc_len, ign_ptr, ign_len, out_ptr, out_len,
                out_needed,
            )
        }
    }) else {
        return fallback();
    };
    serde_json::from_slice(&buf).unwrap_or_else(|_| fallback())
}

pub(crate) fn decode_anointment(embedded_json: &str, mod_text: &str) -> Option<[&'static str; 3]> {
    static HANDLE: OnceLock<Mutex<u64>> = OnceLock::new();
    ensure_blood_thread();
    let handle_mutex = HANDLE.get_or_init(|| {
        let (j_ptr, j_len) = slice_ptr(embedded_json.as_bytes());
        // SAFETY: `j_ptr`/`j_len` reference static immutable JSON bytes for the synchronous call.
        Mutex::new(unsafe { bargain_blood_anointment_open(j_ptr, j_len) })
    });
    let h = lock_handle(handle_mutex);
    if *h == 0 {
        return None;
    }
    let (t_ptr, t_len) = slice_ptr(mod_text.as_bytes());
    let buf = call_json_buf(256, |out_ptr, out_len, out_needed| {
        // SAFETY: `t_ptr`/`t_len` reference valid immutable bytes (or null/0) and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe { bargain_blood_decode_anointment(*h, t_ptr, t_len, out_ptr, out_len, out_needed) }
    })
    .ok()??;
    drop(h);
    let names: [String; 3] = serde_json::from_slice(&buf).ok()?;
    let lookup = |s: &str| EMOTION_NAMES.iter().copied().find(|&name| name == s);
    Some([lookup(&names[0])?, lookup(&names[1])?, lookup(&names[2])?])
}

pub(crate) fn parse_client_log_line(line: &str) -> Option<ClientLogEvent> {
    ensure_blood_thread();
    let (line_ptr, line_len) = slice_ptr(line.as_bytes());
    let buf = call_json_buf(512, |out_ptr, out_len, out_needed| {
        // SAFETY: `line_ptr`/`line_len` reference valid immutable bytes (or null/0) and
        // `out_ptr`/`out_len`/`out_needed` are distinct exclusively borrowed output buffers.
        unsafe { bargain_blood_parse_client_log(line_ptr, line_len, out_ptr, out_len, out_needed) }
    })
    .ok()??;
    serde_json::from_slice(&buf).ok()
}

pub(crate) fn suggest_min_value(
    is_unique: bool,
    value: f64,
    tolerance: f64,
    min_bound: Option<f64>,
    max_bound: Option<f64>,
) -> f64 {
    ensure_blood_thread();
    let (has_min, lo) = min_bound.map_or((0, 0.0), |v| (1, v));
    let (has_max, hi) = max_bound.map_or((0, 0.0), |v| (1, v));
    // SAFETY: Pure scalar FFI call with no pointer arguments or retained state.
    unsafe {
        bargain_blood_suggest_min_value(
            i32::from(is_unique),
            value,
            tolerance,
            has_min,
            lo,
            has_max,
            hi,
        )
    }
}

pub(crate) fn is_negative_better_mod(text: &str, value: f64) -> bool {
    ensure_blood_thread();
    let (t_ptr, t_len) = slice_ptr(text.as_bytes());
    // SAFETY: `t_ptr`/`t_len` reference valid immutable bytes (or null/0) for this synchronous call.
    unsafe { bargain_blood_is_negative_better(t_ptr, t_len, value) != 0 }
}
