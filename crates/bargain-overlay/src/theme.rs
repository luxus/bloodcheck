//! Shared `anomaly-rune-ui` semantic helpers, formatting utilities, and safe URL opening.

use anomaly_rune_ui::color::srgb;
use anomaly_rune_ui::{Paint, PillColors, Tone, surface};
use bargain_parser::{AffixSlot, ModifierOrigin, Rarity};
use bargain_trade::{format_relative_age, now_unix_secs, validate_url};
use rune::{Color, El, Tx, el, row, text};

pub const ALLOWED_BROWSER_HOSTS: &[&str] = &[
    "www.pathofexile.com",
    "poe2scout.com",
    "poe.ninja",
    "beta.craftofexile.com",
    "craftofexile.com",
    "www.poe2wiki.net",
    "poe2db.tw",
    "github.com",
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

/// Returns a hover tooltip describing a modifier origin badge.
#[must_use]
pub const fn origin_badge_help(
    origin: ModifierOrigin,
    affix_slot: Option<AffixSlot>,
) -> &'static str {
    match (origin, affix_slot) {
        (ModifierOrigin::Pseudo, Some(AffixSlot::Prefix)) => "Pseudo — Open prefix affix slot(s)",
        (ModifierOrigin::Pseudo, Some(AffixSlot::Suffix)) => "Pseudo — Open suffix affix slot(s)",
        (ModifierOrigin::Pseudo, None) => "Pseudo — Combined aggregate modifier",
        (ModifierOrigin::Prefix, _) => "Prefix modifier",
        (ModifierOrigin::Suffix, _) => "Suffix modifier",
        (ModifierOrigin::Fractured, Some(AffixSlot::Prefix)) => "Fractured prefix (locked on item)",
        (ModifierOrigin::Fractured, Some(AffixSlot::Suffix)) => "Fractured suffix (locked on item)",
        (ModifierOrigin::Fractured, None) => "Fractured modifier (locked on item)",
        (ModifierOrigin::Desecrated, Some(AffixSlot::Prefix)) => "Desecrated prefix modifier",
        (ModifierOrigin::Desecrated, Some(AffixSlot::Suffix)) => "Desecrated suffix modifier",
        (ModifierOrigin::Desecrated, None) => "Desecrated modifier",
        (ModifierOrigin::Crafted, Some(AffixSlot::Prefix)) => "Crafted prefix modifier",
        (ModifierOrigin::Crafted, Some(AffixSlot::Suffix)) => "Crafted suffix modifier",
        (ModifierOrigin::Crafted, None) => "Crafted modifier",
        (ModifierOrigin::Implicit, _) => "Implicit modifier (inherent to base type)",
        (ModifierOrigin::Rune, _) => "Socketed rune / soul core modifier",
        (ModifierOrigin::Enchant, _) => "Enchantment modifier",
        (ModifierOrigin::Corrupted, _) => "Corrupted implicit / enhancement modifier",
        (ModifierOrigin::Explicit | ModifierOrigin::Mutated, _) => "Explicit modifier",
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

/// Renders a compact `20x20` tinted toggle square (`+` / `−` / `✓` / `?`) without glaring white fill.
#[must_use]
pub fn compact_mod_toggle(
    key: impl Into<String>,
    glyph: &'static str,
    a11y_label: impl Into<String>,
    tone: Tone,
    disabled: bool,
    p: Paint,
) -> El {
    let colors = PillColors::of(p, tone);
    let (top, bottom) = colors.rim;
    let ink = if disabled { p.faint() } else { colors.ink };
    let tip = a11y_label.into();
    let chip = row()
        .key(key.into())
        .size(20.0, 20.0)
        .center()
        .radius(p.m.radii.sm)
        .continuous_corners()
        .fill(colors.fill)
        .border_gradient(surface::RIM, top, bottom)
        .role("button")
        .label(tip.clone())
        .help(tip)
        .child(text(glyph).font(p.strong()).color(ink));
    if disabled { chip } else { chip.hit() }
}

/// Renders a compact tinted filter chip (`ilvl`, `Req`, `AR`, `EV`, `ES`, `Spirit`, `DPS`, `Corrupted`).
#[must_use]
pub fn compact_filter_chip(
    key: impl Into<String>,
    label: impl Into<String>,
    a11y_label: impl Into<String>,
    tone: Tone,
    quiet_off: bool,
    p: Paint,
) -> El {
    let effective_tone = if quiet_off { Tone::Muted } else { tone };
    let colors = PillColors::of(p, effective_tone);
    let (top, bottom) = colors.rim;
    let ink = if quiet_off { p.faint() } else { colors.ink };
    let tip = a11y_label.into();
    row()
        .key(key.into())
        .h(21.0)
        .px(7.0)
        .center()
        .radius(p.m.radii.sm)
        .continuous_corners()
        .fill(colors.fill)
        .border_gradient(surface::RIM, top, bottom)
        .role("button")
        .label(tip.clone())
        .help(tip)
        .hit()
        .child(text(label.into()).font(p.tabular(p.meta())).color(ink))
}

/// Renders a compact color-coded rarity filter chip (`Normal` / `Magic` / `Rare`).
#[must_use]
pub fn rarity_filter_chip(
    key: impl Into<String>,
    label: &'static str,
    a11y_label: &'static str,
    rarity: Rarity,
    active: bool,
    p: Paint,
) -> El {
    let r_color = rarity_color(p, Some(rarity));
    let tone = if active { Tone::Neutral } else { Tone::Muted };
    let colors = PillColors::of(p, tone);
    let (top, bottom) = colors.rim;
    let ink = if active { r_color } else { p.faint() };
    row()
        .key(key.into())
        .h(21.0)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .radius(p.m.radii.sm)
        .continuous_corners()
        .fill(colors.fill)
        .border_gradient(surface::RIM, top, bottom)
        .role("button")
        .label(a11y_label)
        .help(a11y_label)
        .hit()
        .child(el().size(6.0, 6.0).radius(3.0).fill(r_color))
        .child(text(label).font(p.meta()).color(ink))
}

/// Opens an external browser URL only when it passes the HTTPS host allowlist.
pub fn safe_open_url(tx: &mut Tx, url: &str) {
    if validate_url(url, ALLOWED_BROWSER_HOSTS, false).is_ok() {
        let _ = tx.open_url(url);
    } else {
        eprintln!("bargain_poe2 refused to open disallowed browser URL");
    }
}
