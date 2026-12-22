//! Pure Rust Path of Exile 2 clipboard item parser, stat matcher, and `Client.txt` parser.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod anointments;
#[cfg(all(target_os = "linux", feature = "blood-engine"))]
mod blood_bridge;
pub mod client_txt;
pub mod item;
pub mod model;
pub mod preselect;
pub mod pseudo;
pub mod stats;
pub mod waystone;

pub use anointments::{EMOTION_NAMES, decode_anointment};

pub use client_txt::{
    ClientLogEvent, clean_whisper_sender, parse_client_log_chunk, parse_client_log_line,
    whisper_reply_templates,
};
pub use item::{SECTION_SEPARATOR, parse_item, parse_item_default, parse_raw_sections};
pub use model::{
    AffixSlot, ArmourStats, GemStats, ItemCategory, ItemFlags, ModValue, ModifierOrigin,
    ParseError, ParsedItem, ParsedModifier, Rarity, Requirements, StackSize, WaystoneStats,
    WeaponStats, scale_to_quality_20,
};
pub use preselect::{
    IMPLICIT_CANNOT_LOAD_AMMO_ID, PSEUDO_EMPTY_PREFIX_ID, PSEUDO_EMPTY_SUFFIX_ID, PSEUDO_INC_ES_ID,
    PSEUDO_INC_MS_ID, PSEUDO_TOTAL_ALL_ATTRS_ID, PSEUDO_TOTAL_ALL_ELE_RES_ID,
    PSEUDO_TOTAL_CHAOS_RES_ID, PSEUDO_TOTAL_DEX_ID, PSEUDO_TOTAL_ELE_RES_ID, PSEUDO_TOTAL_ES_ID,
    PSEUDO_TOTAL_INT_ID, PSEUDO_TOTAL_LIFE_ID, PSEUDO_TOTAL_MANA_ID, PSEUDO_TOTAL_STR_ID,
    PSEUDO_USES_REMAINING_ID, PreselectMode, PreselectOverrides, PreselectPlan, PseudoModCandidate,
    build_preselect_plan, build_preselect_plan_with_overrides, is_negative_better_mod,
};
pub use pseudo::build_aggregate_pseudos;
pub use stats::{
    StatDatabase, StatEntry, StatMatch, extract_mod_template, install_runtime_stats_json,
    runtime_stats, suggest_min_value, suggest_min_value_bounded, suggest_unique_min_value,
};
pub use waystone::{WaystoneDanger, WaystoneWarning, analyze_waystone_dangers};
