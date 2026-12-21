//! Offline demo [`ActiveCheck`] fixtures used by `--demo-item` and headless previews.

use bargain_parser::{ParsedItem, PreselectMode, parse_item_default};
#[cfg(debug_assertions)]
use bargain_trade::{EconomyEntry, EconomySource};
use bargain_trade::{
    PriceCheckResult, PriceDistribution, TradeListing, now_unix_secs, trade2_browser_url_with_query,
};

#[cfg(debug_assertions)]
use crate::state::ModFilterMode;
use crate::state::{ActiveCheck, SearchOutcome};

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
        icon_url: None,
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
        icon_url: None,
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
