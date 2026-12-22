//! Fixture and invariant test suite for `bargain-parser`.

use bargain_parser::{
    ItemCategory, ModifierOrigin, Rarity, parse_client_log_line, parse_item_default,
};

#[test]
fn parses_rare_body_armour_brood_coat() {
    let text = "\
Item Class: Body Armours
Rarity: Rare
Brood Coat
Slipstrike Vest
--------
Evasion Rating: 953
--------
Requires: Level 70, 121 Dex
--------
Item Level: 75
--------
+231 to Evasion Rating
27% increased Evasion Rating
+32% to Fire Resistance
+21% to Cold Resistance
";
    let item = parse_item_default(text).unwrap();
    assert_eq!(item.category, Some(ItemCategory::BodyArmour));
    assert_eq!(item.rarity, Some(Rarity::Rare));
    assert_eq!(item.name.as_deref(), Some("Brood Coat"));
    assert_eq!(item.base_type.as_deref(), Some("Slipstrike Vest"));
    assert_eq!(item.armour.evasion, Some(953));
    assert_eq!(item.requirements.level, Some(70));
    assert_eq!(item.requirements.dexterity, Some(121));
    assert_eq!(item.item_level, Some(75));
    assert_eq!(item.modifiers.len(), 4);
    assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
    assert!(item.modifiers.iter().all(|m| m.stat_id.is_some()));
}

#[test]
fn parses_rare_crossbow_and_computes_dps() {
    let text = "\
Item Class: Crossbows
Rarity: Rare
Doom Bolt
Dyad Crossbow
--------
Quality: +20%
Physical Damage: 80-120
Elemental Damage: 20-40, 10-30
Critical Hit Chance: 8.50%
Attacks per Second: 1.50
Reload Time: 0.75
--------
Requirements:
Level: 65
Str: 80
Dex: 80
--------
Item Level: 81
--------
120% increased Physical Damage
Adds 15 to 25 Fire Damage
25% increased Attack Speed
";
    let item = parse_item_default(text).unwrap();
    assert_eq!(item.category, Some(ItemCategory::Crossbow));
    assert_eq!(item.quality, Some(20));
    assert_eq!(item.requirements.level, Some(65));
    assert_eq!(item.requirements.strength, Some(80));
    assert_eq!(item.requirements.dexterity, Some(80));
    assert!((item.weapon.physical_dps().unwrap() - 150.0).abs() < 1e-6);
    assert!((item.weapon.elemental_dps().unwrap() - 75.0).abs() < 1e-6);
    assert!((item.weapon.total_dps().unwrap() - 225.0).abs() < 1e-6);
    assert_eq!(item.weapon.reload_time, Some(0.75));
    assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
}

#[test]
fn parses_unique_ring_with_implicit_corrupted_and_price_note() {
    let text = "\
Item Class: Rings
Rarity: Unique
Original Sin
Amethyst Ring
--------
Requires: Level 52
--------
Item Level: 84
--------
+22% to Chaos Resistance (implicit)
--------
+18% to all Elemental Resistances
+75 to maximum Life
--------
Corrupted
--------
Note: ~price 2 divine
";
    let item = parse_item_default(text).unwrap();
    assert_eq!(item.category, Some(ItemCategory::Ring));
    assert_eq!(item.rarity, Some(Rarity::Unique));
    assert!(item.flags.corrupted);
    assert_eq!(item.price_note.as_deref(), Some("~price 2 divine"));
    assert_eq!(item.modifiers[0].origin, ModifierOrigin::Implicit);
    assert_eq!(
        item.modifiers[0].stat_id.as_deref(),
        Some("implicit.stat_2923486259")
    );
    assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
}

#[test]
fn parses_waystone_tier_15() {
    let text = "\
Item Class: Waystones
Rarity: Rare
Grim Horizon
Waystone (Tier 15)
--------
Waystone Tier: 15
Monster Level: 79
Revives Available: 2
Monster Pack Size: +24%
Magic Monsters: +35%
Rare Monsters: +42%
Item Rarity: +80%
Item Quantity: +18%
Waystone Drop Chance: +140%
--------
Item Level: 79
--------
24% increased Pack Size in Map
Map has 35% increased Magic Monsters
";
    let item = parse_item_default(text).unwrap();
    assert_eq!(item.category, Some(ItemCategory::Waystone));
    assert_eq!(item.waystone.tier, Some(15));
    assert_eq!(item.waystone.monster_level, Some(79));
    assert_eq!(item.waystone.revives, Some(2));
    assert_eq!(item.waystone.pack_size, Some(24));
    assert_eq!(item.waystone.magic_monsters, Some(35));
    assert_eq!(item.waystone.rare_monsters, Some(42));
    assert_eq!(item.waystone.item_rarity, Some(80));
    assert_eq!(item.waystone.item_quantity, Some(18));
    assert_eq!(item.waystone.waystone_drop_chance, Some(140));
    assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
}

#[test]
fn parses_currency_and_skill_gem() {
    let currency = "\
Item Class: Stackable Currency
Rarity: Currency
Exalted Orb
--------
Stack Size: 40/20
--------
Right click this item then left click a rare item to augment it.
";
    let cur = parse_item_default(currency).unwrap();
    assert_eq!(cur.category, Some(ItemCategory::Currency));
    assert_eq!(cur.rarity, Some(Rarity::Currency));
    assert_eq!(cur.base_type.as_deref(), Some("Exalted Orb"));
    assert_eq!(cur.stack_size.unwrap().current, 40);
    assert_eq!(cur.stack_size.unwrap().max, 20);
    assert!(cur.unparsed.is_empty(), "unparsed: {:?}", cur.unparsed);

    let gem = "\
Item Class: Skill Gems
Rarity: Gem
Spark
--------
Level: 19
Quality: +20%
--------
Place into an empty Skill Socket to grant this skill.
";
    let skill = parse_item_default(gem).unwrap();
    assert_eq!(skill.category, Some(ItemCategory::SkillGem));
    assert_eq!(skill.gem.level, Some(19));
    assert_eq!(skill.quality, Some(20));
    assert!(skill.unparsed.is_empty(), "unparsed: {:?}", skill.unparsed);
}

#[test]
fn parses_advanced_mods_sockets_and_sanctified() {
    let text = "\
Item Class: Body Armours
Rarity: Rare
Spirit Shroud
Expert Waxed Jacket
--------
Sockets: S S
--------
Item Level: 82
--------
{ Rune Modifier }
+12% to Fire Resistance (rune)
--------
{ Fractured Prefix Modifier \"Tiered\" (Tier: 1) — Life }
+115(110-119) to maximum Life
{ Desecrated Suffix Modifier \"Cursed\" (Tier: 2) — Chaos }
+28(25-30)% to Chaos Resistance
{ Suffix Modifier \"of the Fox\" (Tier: 3) — Speed }
30(25-30)% increased Movement Speed
--------
Sanctified
";
    let item = parse_item_default(text).unwrap();
    assert_eq!(item.augment_sockets, Some(2));
    assert!(item.flags.sanctified);
    assert!(item.flags.fractured);
    assert!(item.flags.desecrated);
    assert_eq!(item.modifiers.len(), 4);
    assert_eq!(item.modifiers[0].origin, ModifierOrigin::Rune);
    assert_eq!(
        item.modifiers[0].stat_id.as_deref(),
        Some("rune.stat_3372524247")
    );
    assert_eq!(item.modifiers[1].origin, ModifierOrigin::Fractured);
    assert_eq!(item.modifiers[1].tier, Some(1));
    assert_eq!(item.modifiers[1].name.as_deref(), Some("Tiered"));
    assert_eq!(
        item.modifiers[1].stat_id.as_deref(),
        Some("fractured.stat_3299347043")
    );
    assert_eq!(item.modifiers[2].origin, ModifierOrigin::Desecrated);
    assert_eq!(
        item.modifiers[2].stat_id.as_deref(),
        Some("desecrated.stat_2923486259")
    );
    assert_eq!(item.modifiers[3].origin, ModifierOrigin::Suffix);
    assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
}

#[test]
fn invariant_every_unmatched_mod_lands_in_unparsed() {
    let text = "\
Item Class: Rings
Rarity: Rare
Mystery Band
Ruby Ring
--------
Item Level: 70
--------
+45 to maximum Life
Grants 7% chance to summon a dancing cheese wheel
";
    let item = parse_item_default(text).unwrap();
    assert_eq!(item.modifiers.len(), 2);
    assert!(item.modifiers[0].stat_id.is_some());
    assert!(item.modifiers[1].stat_id.is_none());
    assert!(
        item.unparsed
            .contains(&"Grants 7% chance to summon a dancing cheese wheel".to_owned())
    );
}

#[test]
fn never_panics_on_generated_and_malformed_utf8_inputs() {
    let tokens = [
        "Item Class: ",
        "Rarity: Rare",
        "--------",
        "{ Prefix Modifier \"",
        "}",
        "+999999999999999999999999%",
        "(12-34)",
        "()\r\n",
        "Requires: Level , Str",
        "Physical Damage: abc-def",
        "Stack Size: 1/",
        "✦ÆØÅ日本語",
        "You cannot use this item.",
        "Note: ~price ",
        "[INFO Client 1] @From : ",
    ];

    let mut seed: u64 = 0x5EED_C0DE_1234_5678;
    for _ in 0..500 {
        let mut buf = String::new();
        let count = usize::try_from(next_u64(&mut seed) % 12).unwrap();
        for _ in 0..count {
            let idx = usize::try_from(next_u64(&mut seed) % tokens.len() as u64).unwrap();
            buf.push_str(tokens[idx]);
            buf.push('\n');
        }
        let _ = parse_item_default(&buf);
        let _ = parse_client_log_line(&buf);
    }
}

fn next_u64(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

#[test]
fn parses_superior_and_exceptional_normal_bases_and_split_ele_damage() {
    let hexed_blade = "\
Item Class: Daggers
Rarity: Normal
Superior Hexed Blade
--------
Quality: +5% (augmented)
Physical Damage: 21-44 (augmented)
Cold Damage: 6-14 (cold)
Critical Hit Chance: 17.50%
Attacks per Second: 1.80
--------
Requires: Level 67, 78 (unmet) Dex, 57 Int
--------
Item Level: 75
";
    let item = parse_item_default(hexed_blade).unwrap();
    assert_eq!(item.category, Some(ItemCategory::Dagger));
    assert_eq!(item.rarity, Some(Rarity::Normal));
    assert!(item.name.is_none());
    assert_eq!(item.base_type.as_deref(), Some("Hexed Blade"));
    assert_eq!(item.quality, Some(5));
    assert_eq!(item.weapon.physical_damage, Some((21.0, 44.0)));
    assert_eq!(item.weapon.elemental_damage, vec![(6.0, 14.0)]);
    assert!((item.weapon.elemental_dps().unwrap() - 18.0).abs() < 1e-6);
    assert!((item.weapon.total_dps().unwrap() - 76.5).abs() < 1e-6);
    assert_eq!(item.requirements.level, Some(67));
    assert_eq!(item.requirements.dexterity, Some(78));
    assert_eq!(item.requirements.intelligence, Some(57));
    assert_eq!(item.item_level, Some(75));
    assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);

    let exceptional_multi = "\
Item Class: Daggers
Rarity: Normal
Superior Exceptional Hexed Blade
--------
Quality: +24% (augmented)
Physical Damage: 20-40
Fire Damage: 5-15 (fire)
Lightning Damage: 1-9 (lightning)
Attacks per Second: 1.00
--------
Item Level: 82
";
    let exc = parse_item_default(exceptional_multi).unwrap();
    assert_eq!(exc.base_type.as_deref(), Some("Hexed Blade"));
    assert_eq!(exc.weapon.elemental_damage, vec![(5.0, 15.0), (1.0, 9.0)]);
    assert!((exc.weapon.elemental_dps().unwrap() - 15.0).abs() < 1e-6);

    let currency = "\
Item Class: Stackable Currency
Rarity: Currency
Superior Orb
--------
Stack Size: 1/10
";
    assert_eq!(
        parse_item_default(currency).unwrap().base_type.as_deref(),
        Some("Superior Orb")
    );

    let quest = "\
Item Class: Quest Items
Rarity: Quest
Exceptional Relic
";
    assert_eq!(
        parse_item_default(quest).unwrap().base_type.as_deref(),
        Some("Exceptional Relic")
    );
}
