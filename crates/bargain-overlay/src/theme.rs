//! PoE 2 visual palette (linear sRGB), typography tokens, formatting helpers, and safe URL opening.

use bargain_parser::{ModifierOrigin, Rarity};
use bargain_trade::validate_url;
use rune::{Color, TextStyle, Tx};

pub const ALLOWED_BROWSER_HOSTS: &[&str] = &["www.pathofexile.com", "poe2scout.com"];

// Linear sRGB values decoded from sRGB hex codes (Rune `Color` stores linear light).
// #100E0C (a=0.96)
pub const BG_CARD: Color = Color {
    r: 0.0052,
    g: 0.0044,
    b: 0.0037,
    a: 0.96,
};
// #181512 (a=0.96)
pub const BG_PANEL: Color = Color {
    r: 0.0091,
    g: 0.0075,
    b: 0.0060,
    a: 0.96,
};
// #1E1A16 (a=0.92)
pub const BG_ROW_ALT: Color = Color {
    r: 0.0130,
    g: 0.0103,
    b: 0.0080,
    a: 0.92,
};
// #0B0A08
pub const BG_INPUT: Color = Color {
    r: 0.0033,
    g: 0.0030,
    b: 0.0024,
    a: 1.0,
};
// #0E0C0A
pub const BG_WINDOW: Color = Color {
    r: 0.0044,
    g: 0.0037,
    b: 0.0030,
    a: 1.0,
};

// #A68449 (antique gold)
pub const BORDER_GOLD: Color = Color {
    r: 0.3813,
    g: 0.2307,
    b: 0.0666,
    a: 0.92,
};
// #3B3226
pub const BORDER_SUBTLE: Color = Color {
    r: 0.0437,
    g: 0.0319,
    b: 0.0194,
    a: 0.95,
};

// #EFE5D1
pub const TEXT_MAIN: Color = Color {
    r: 0.8632,
    g: 0.7835,
    b: 0.6376,
    a: 1.0,
};
// #B3A58C
pub const TEXT_MUTED: Color = Color {
    r: 0.4508,
    g: 0.3763,
    b: 0.2623,
    a: 1.0,
};
// #7D7260
pub const TEXT_DIM: Color = Color {
    r: 0.2051,
    g: 0.1683,
    b: 0.1169,
    a: 1.0,
};
// #E8B856
pub const TEXT_AMBER: Color = Color {
    r: 0.8070,
    g: 0.4793,
    b: 0.0931,
    a: 1.0,
};
// #86D18B
pub const TEXT_OK: Color = Color {
    r: 0.2384,
    g: 0.6376,
    b: 0.2582,
    a: 1.0,
};
// #E56C63
pub const TEXT_ERROR: Color = Color {
    r: 0.7835,
    g: 0.1499,
    b: 0.1248,
    a: 1.0,
};

// #2B241B
pub const BTN_BG: Color = Color {
    r: 0.0242,
    g: 0.0176,
    b: 0.0110,
    a: 1.0,
};
// #3D3224
pub const BTN_HOVER: Color = Color {
    r: 0.0467,
    g: 0.0319,
    b: 0.0176,
    a: 1.0,
};
// #5E431E
pub const BTN_PRIMARY_BG: Color = Color {
    r: 0.1119,
    g: 0.0561,
    b: 0.0130,
    a: 1.0,
};
// #7A5828
pub const BTN_PRIMARY_HOVER: Color = Color {
    r: 0.1946,
    g: 0.0976,
    b: 0.0212,
    a: 1.0,
};
// #3E301B
pub const PILL_ACTIVE_BG: Color = Color {
    r: 0.0482,
    g: 0.0296,
    b: 0.0110,
    a: 1.0,
};
// #1D1A16
pub const PILL_OFF_BG: Color = Color {
    r: 0.0123,
    g: 0.0103,
    b: 0.0080,
    a: 1.0,
};
// #33220B
pub const BANNER_WARN_BG: Color = Color {
    r: 0.0331,
    g: 0.0160,
    b: 0.0033,
    a: 0.96,
};
// #331311
pub const BANNER_ERR_BG: Color = Color {
    r: 0.0331,
    g: 0.0065,
    b: 0.0056,
    a: 0.96,
};
// #142B16
pub const BANNER_OK_BG: Color = Color {
    r: 0.0070,
    g: 0.0242,
    b: 0.0080,
    a: 0.96,
};

pub const FONT_TITLE: TextStyle = TextStyle::new(16.0, 600.0);
pub const FONT_SECTION: TextStyle = TextStyle::new(11.5, 600.0);
pub const FONT_BODY: TextStyle = TextStyle::new(12.0, 400.0);
pub const FONT_MONO: TextStyle = TextStyle::new(11.5, 500.0);
pub const FONT_DETAIL: TextStyle = TextStyle::new(10.5, 400.0);
pub const FONT_BADGE: TextStyle = TextStyle::new(9.5, 600.0);
pub const FONT_BUTTON: TextStyle = TextStyle::new(11.0, 500.0);
pub const FONT_STAT_VALUE: TextStyle = TextStyle::new(14.0, 600.0);

/// Returns the PoE 2 rarity accent color for an item header.
#[must_use]
pub const fn rarity_color(rarity: Option<Rarity>) -> Color {
    match rarity {
        // #F2D16B (Rare gold)
        Some(Rarity::Rare) => Color {
            r: 0.8879,
            g: 0.6376,
            b: 0.1470,
            a: 1.0,
        },
        // #DE7833 (Unique copper/orange)
        Some(Rarity::Unique) => Color {
            r: 0.7231,
            g: 0.1878,
            b: 0.0331,
            a: 1.0,
        },
        // #889EFF (Magic blue)
        Some(Rarity::Magic) => Color {
            r: 0.2462,
            g: 0.3419,
            b: 1.0,
            a: 1.0,
        },
        // #CCB380 (Currency beige)
        Some(Rarity::Currency) => Color {
            r: 0.6038,
            g: 0.4508,
            b: 0.2159,
            a: 1.0,
        },
        // #41C2B8 (Gem teal)
        Some(Rarity::Gem) => Color {
            r: 0.0529,
            g: 0.5395,
            b: 0.4793,
            a: 1.0,
        },
        _ => TEXT_MAIN,
    }
}

/// Returns a short origin badge label and accent color for a parsed modifier.
#[must_use]
pub const fn origin_badge(origin: ModifierOrigin) -> (&'static str, Color) {
    match origin {
        ModifierOrigin::Implicit => (
            "IMP",
            Color {
                r: 0.2462,
                g: 0.4621,
                b: 0.8388,
                a: 1.0,
            },
        ),
        ModifierOrigin::Rune => (
            "RUNE",
            Color {
                r: 0.1946,
                g: 0.6724,
                b: 0.6172,
                a: 1.0,
            },
        ),
        ModifierOrigin::Fractured => (
            "FRAC",
            Color {
                r: 0.8070,
                g: 0.4910,
                b: 0.0976,
                a: 1.0,
            },
        ),
        ModifierOrigin::Desecrated => (
            "DESC",
            Color {
                r: 0.3005,
                g: 0.6308,
                b: 0.1301,
                a: 1.0,
            },
        ),
        ModifierOrigin::Enchant | ModifierOrigin::Corrupted => (
            "ENCH",
            Color {
                r: 0.6867,
                g: 0.1946,
                b: 0.2307,
                a: 1.0,
            },
        ),
        ModifierOrigin::Crafted => (
            "CRFT",
            Color {
                r: 0.4300,
                g: 0.5776,
                b: 0.8879,
                a: 1.0,
            },
        ),
        ModifierOrigin::Explicit
        | ModifierOrigin::Prefix
        | ModifierOrigin::Suffix
        | ModifierOrigin::Mutated => (
            "EXP",
            Color {
                r: 0.4179,
                g: 0.3712,
                b: 0.2918,
                a: 1.0,
            },
        ),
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

/// Trims an ISO-8601 timestamp down to a compact `YYYY-MM-DD HH:MM` label.
#[must_use]
pub fn compact_indexed(raw: Option<&str>) -> String {
    let Some(ts) = raw else {
        return "—".to_owned();
    };
    let trimmed = ts.trim();
    if trimmed.len() >= 16 && trimmed.as_bytes().get(10) == Some(&b'T') {
        format!("{} {}", &trimmed[..10], &trimmed[11..16])
    } else {
        clip_line(trimmed, 16)
    }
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
