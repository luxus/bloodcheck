//! Shared `anomaly-rune-ui` semantic helpers, formatting utilities, and safe URL opening.

use anomaly_rune_ui::color::srgb;
use anomaly_rune_ui::{Paint, Tone};
use bargain_parser::{AffixSlot, ModifierOrigin, Rarity};
use bargain_trade::{format_relative_age, now_unix_secs, validate_url};
use rune::{Color, Tx};

pub const ALLOWED_BROWSER_HOSTS: &[&str] = &[
    "www.pathofexile.com",
    "poe2scout.com",
    "poe.ninja",
    "beta.craftofexile.com",
    "craftofexile.com",
];

/// Returns the PoE 2 rarity accent color decoded via `anomaly-rune-ui`.
#[must_use]
pub fn rarity_color(p: Paint, rarity: Option<Rarity>) -> Color {
    match rarity {
        Some(Rarity::Rare) => srgb(0x00F2_D16B),
        Some(Rarity::Unique) => srgb(0x00DE_7833),
        Some(Rarity::Magic) => srgb(0x0088_9EFF),
        Some(Rarity::Currency) => srgb(0x00CC_B380),
        Some(Rarity::Gem) => srgb(0x0041_C2B8),
        _ => p.text(),
    }
}

/// Returns a short origin badge label and semantic `anomaly-rune-ui` tone.
#[must_use]
pub const fn origin_badge(
    origin: ModifierOrigin,
    affix_slot: Option<AffixSlot>,
) -> (&'static str, Tone) {
    match (origin, affix_slot) {
        (ModifierOrigin::Pseudo, Some(AffixSlot::Prefix)) => ("PRE", Tone::Muted),
        (ModifierOrigin::Pseudo, Some(AffixSlot::Suffix)) => ("SUF", Tone::Muted),
        (ModifierOrigin::Pseudo, None) => ("PSDO", Tone::Accent),
        (ModifierOrigin::Prefix, _) => ("PRE", Tone::Accent),
        (ModifierOrigin::Suffix, _) => ("SUF", Tone::Success),
        (ModifierOrigin::Fractured, Some(AffixSlot::Prefix)) => ("FRAC·P", Tone::Warning),
        (ModifierOrigin::Fractured, Some(AffixSlot::Suffix)) => ("FRAC·S", Tone::Warning),
        (ModifierOrigin::Fractured, None) => ("FRAC", Tone::Warning),
        (ModifierOrigin::Desecrated, Some(AffixSlot::Prefix)) => ("DESC·P", Tone::Success),
        (ModifierOrigin::Desecrated, Some(AffixSlot::Suffix)) => ("DESC·S", Tone::Success),
        (ModifierOrigin::Desecrated, None) => ("DESC", Tone::Success),
        (ModifierOrigin::Crafted, Some(AffixSlot::Prefix)) => ("CRFT·P", Tone::Muted),
        (ModifierOrigin::Crafted, Some(AffixSlot::Suffix)) => ("CRFT·S", Tone::Muted),
        (ModifierOrigin::Crafted, None) => ("CRFT", Tone::Muted),
        (ModifierOrigin::Implicit, _) => ("IMP", Tone::Accent),
        (ModifierOrigin::Rune, _) => ("RUNE", Tone::Accent),
        (ModifierOrigin::Enchant | ModifierOrigin::Corrupted, _) => ("ENCH", Tone::Danger),
        (ModifierOrigin::Explicit | ModifierOrigin::Mutated, _) => ("EXP", Tone::Muted),
    }
}

/// Abbreviates common GGG currency IDs for compact display in listing rows.
#[must_use]
pub fn short_currency(currency: &str) -> &str {
    match currency {
        "exalted" => "ex",
        "divine" => "div",
        "chaos" => "chaos",
        "regal" => "regal",
        "alchemy" => "alch",
        "transmute" => "trans",
        "aug" => "aug",
        "mirror" => "mirror",
        other => other,
    }
}

/// Formats numeric prices or filter bounds cleanly without trailing `.0`.
#[must_use]
pub fn format_amount(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let rounded = value.round();
    if (value - rounded).abs() < 0.005 {
        format!("{rounded:.0}")
    } else if (value * 10.0 - (value * 10.0).round()).abs() < 0.01 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

/// Formats an ISO-8601 UTC timestamp as a compact relative age (`30s ago`, `12m ago`, `2h ago`, `3d ago`).
#[must_use]
pub fn compact_indexed(raw: Option<&str>) -> String {
    format_relative_age(raw, now_unix_secs())
}

/// Truncates a string to at most `max_chars` Unicode scalars with an ellipsis.
#[must_use]
pub fn clip_line(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Opens an external browser URL only when it passes the HTTPS host allowlist.
pub fn safe_open_url(tx: &mut Tx, url: &str) {
    if validate_url(url, ALLOWED_BROWSER_HOSTS, false).is_ok() {
        let _ = tx.open_url(url);
    } else {
        eprintln!("bargain_poe2 refused to open disallowed browser URL");
    }
}
