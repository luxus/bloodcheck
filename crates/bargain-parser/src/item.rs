//! Path of Exile 2 clipboard item text parser (plain `Ctrl+C` and advanced `Ctrl+Alt+C`).

#[cfg(any(test, not(all(target_os = "linux", feature = "blood-engine"))))]
use crate::model::{AffixSlot, ItemCategory, ModifierOrigin, Rarity};
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use crate::model::{ModValue, ParsedModifier, StackSize};
use crate::model::{ParseError, ParsedItem};
use crate::stats::StatDatabase;
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use crate::stats::extract_mod_template;

/// Separator line used by PoE 2 clipboard item text.
pub const SECTION_SEPARATOR: &str = "--------";

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
const CANNOT_USE_PREFIX: &str = "You cannot use this item.";

/// Splits raw PoE 2 clipboard text into non-empty trimmed sections.
///
/// Handles both LF and CRLF line endings without panicking on arbitrary UTF-8.
#[must_use]
pub fn parse_raw_sections(input: &str) -> Vec<&str> {
    let mut sections = Vec::new();
    let mut start = 0usize;
    let mut cursor = 0usize;

    for line in input.split_inclusive('\n') {
        let trimmed_line = line.trim_end_matches(['\r', '\n']);
        if trimmed_line == SECTION_SEPARATOR {
            if let Some(chunk) = input.get(start..cursor) {
                let trimmed = chunk.trim();
                if !trimmed.is_empty() {
                    sections.push(trimmed);
                }
            }
            start = cursor + line.len();
        }
        cursor += line.len();
    }

    if let Some(tail) = input.get(start..) {
        let trimmed = tail.trim();
        if !trimmed.is_empty() {
            sections.push(trimmed);
        }
    }

    sections
}

/// Parses PoE 2 clipboard text using the embedded curated `trade2` stat database.
///
/// # Errors
/// Returns [`ParseError::EmptyInput`] or [`ParseError::MissingHeader`] when the
/// text does not begin with a valid PoE 2 header.
pub fn parse_item_default(input: &str) -> Result<ParsedItem, ParseError> {
    if let Some(db) = crate::stats::runtime_stats() {
        return parse_item(input, &db);
    }
    parse_item(input, StatDatabase::embedded())
}

/// Parses PoE 2 clipboard text and matches modifiers against `stats`.
///
/// Unknown non-reminder lines are retained in [`ParsedItem::unparsed`].
///
/// # Errors
/// Returns [`ParseError::EmptyInput`] or [`ParseError::MissingHeader`] when the
/// text does not begin with a valid PoE 2 header.
pub fn parse_item(input: &str, stats: &StatDatabase) -> Result<ParsedItem, ParseError> {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        let handle = if let Some(h) = stats.blood_handle() {
            h
        } else {
            crate::blood_bridge::empty_stats_handle().ok_or_else(|| {
                ParseError::InvalidStatsJson("Blood empty stats handle unavailable".to_owned())
            })?
        };
        crate::blood_bridge::parse_item(input, handle)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let raw_sections = parse_raw_sections(input);
        if raw_sections.is_empty() {
            return Err(ParseError::EmptyInput);
        }

        let mut item = ParsedItem {
            sections: raw_sections.iter().map(|s| (*s).to_owned()).collect(),
            ..ParsedItem::default()
        };

        let header_lines = clean_lines(raw_sections[0]);
        parse_header(&header_lines, &mut item)?;

        let mut in_modifiers = false;
        for section in raw_sections.iter().skip(1) {
            let lines = clean_lines(section);
            if lines.is_empty() {
                continue;
            }
            if parse_flag_section(&lines, &mut item)
                || parse_price_note_section(&lines, &mut item)
                || parse_requirements_section(&lines, &mut item)
                || parse_item_level_section(&lines, &mut item)
                || parse_sockets_section(&lines, &mut item)
            {
                continue;
            }
            if !in_modifiers && parse_property_section(&lines, &mut item) {
                continue;
            }
            if item.rarity == Some(Rarity::Currency) && !is_modifier_section(&lines) {
                continue;
            }
            if is_modifier_section(&lines) || in_modifiers || item.rarity.is_some() {
                if is_flavor_text_section(&lines, &item) {
                    continue;
                }
                in_modifiers = true;
                parse_modifier_section(&lines, stats, &mut item);
            } else {
                for line in lines {
                    item.unparsed.push(line.to_owned());
                }
            }
        }

        Ok(item)
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn clean_lines(section: &str) -> Vec<&str> {
    section
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(CANNOT_USE_PREFIX))
        .collect()
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_header(lines: &[&str], item: &mut ParsedItem) -> Result<(), ParseError> {
    let mut name_lines = Vec::new();
    let mut saw_header_field = false;

    for line in lines {
        if let Some(rest) = line.strip_prefix("Item Class:") {
            let class = rest.trim();
            class.clone_into(&mut item.item_class);
            item.category = Some(ItemCategory::from_item_class(class));
            saw_header_field = true;
        } else if let Some(rest) = line.strip_prefix("Rarity:") {
            item.rarity = Some(Rarity::from_label(rest));
            saw_header_field = true;
        } else {
            name_lines.push(*line);
        }
    }

    if !saw_header_field {
        return Err(ParseError::MissingHeader);
    }

    match name_lines.as_slice() {
        [single] => {
            item.base_type = Some(strip_base_type_prefixes(single, item.rarity));
        }
        [name, base, ..] => {
            item.name = Some((*name).to_owned());
            item.base_type = Some(strip_base_type_prefixes(base, item.rarity));
        }
        [] => {}
    }

    Ok(())
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn strip_base_type_prefixes(raw: &str, rarity: Option<Rarity>) -> String {
    let mut s = raw.trim();
    if matches!(
        rarity,
        Some(Rarity::Currency | Rarity::DivinationCard | Rarity::Quest)
    ) {
        return s.to_owned();
    }
    loop {
        let next = s
            .strip_prefix("Superior ")
            .or_else(|| s.strip_prefix("Exceptional "))
            .map(str::trim);
        match next {
            Some(rest) if !rest.is_empty() => s = rest,
            _ => break,
        }
    }
    s.to_owned()
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_flag_section(lines: &[&str], item: &mut ParsedItem) -> bool {
    if lines.len() != 1 {
        return false;
    }
    match lines[0] {
        "Corrupted" => item.flags.corrupted = true,
        "Mirrored" => item.flags.mirrored = true,
        "Sanctified" => item.flags.sanctified = true,
        "Unidentified" => item.flags.unidentified = true,
        "Fractured Item" => item.flags.fractured = true,
        "Desecrated Item" => item.flags.desecrated = true,
        "Foil Unique" => item.flags.foil = true,
        _ => return false,
    }
    true
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_price_note_section(lines: &[&str], item: &mut ParsedItem) -> bool {
    if lines.len() == 1
        && let Some(rest) = lines[0].strip_prefix("Note:")
    {
        item.price_note = Some(rest.trim().to_owned());
        return true;
    }
    false
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_item_level_section(lines: &[&str], item: &mut ParsedItem) -> bool {
    let mut matched = false;
    for line in lines {
        if let Some(rest) = line.strip_prefix("Item Level:") {
            item.item_level = parse_first_u32(rest);
            matched = true;
        } else if let Some(rest) = line.strip_prefix("Area Level:") {
            item.area_level = parse_first_u32(rest);
            matched = true;
        }
    }
    matched
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_sockets_section(lines: &[&str], item: &mut ParsedItem) -> bool {
    if lines.len() == 1
        && let Some(rest) = lines[0].strip_prefix("Sockets:")
    {
        let count = rest.chars().filter(|c| *c == 'S').count();
        item.augment_sockets = u32::try_from(count).ok();
        return true;
    }
    false
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_requirements_section(lines: &[&str], item: &mut ParsedItem) -> bool {
    let first = lines[0];
    if first == "Requirements:" {
        for line in lines.iter().skip(1) {
            if let Some(rest) = line.strip_prefix("Level:") {
                item.requirements.level = parse_first_u32(rest);
            } else if let Some(rest) = line.strip_prefix("Str:") {
                item.requirements.strength = parse_first_u32(rest);
            } else if let Some(rest) = line.strip_prefix("Dex:") {
                item.requirements.dexterity = parse_first_u32(rest);
            } else if let Some(rest) = line.strip_prefix("Int:") {
                item.requirements.intelligence = parse_first_u32(rest);
            }
        }
        return true;
    }
    if let Some(rest) = first.strip_prefix("Requires:") {
        for part in rest.split(',') {
            let trimmed = part.trim();
            if let Some(num) = trimmed.strip_prefix("Level ") {
                item.requirements.level = parse_first_u32(num);
            } else if trimmed.ends_with("Str") {
                item.requirements.strength = parse_first_u32(trimmed);
            } else if trimmed.ends_with("Dex") {
                item.requirements.dexterity = parse_first_u32(trimmed);
            } else if trimmed.ends_with("Int") {
                item.requirements.intelligence = parse_first_u32(trimmed);
            }
        }
        return true;
    }
    false
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_property_section(lines: &[&str], item: &mut ParsedItem) -> bool {
    let mut parsed_any = false;
    let is_gem = item.rarity == Some(Rarity::Gem)
        || matches!(
            item.category,
            Some(ItemCategory::SkillGem | ItemCategory::SupportGem | ItemCategory::MetaGem)
        );

    for line in lines {
        if parse_core_property(line, is_gem, item)
            || parse_combat_property(line, item)
            || parse_waystone_property(line, item)
            || parse_flask_or_charm_property(line, item)
        {
            parsed_any = true;
        }
    }

    parsed_any
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_core_property(line: &str, is_gem: bool, item: &mut ParsedItem) -> bool {
    if let Some(rest) = line.strip_prefix("Quality:").or_else(|| {
        line.strip_prefix("Quality (")
            .and_then(|after| after.split_once("):").map(|(_, val)| val))
    }) {
        item.quality = parse_first_u32(rest);
        return true;
    }
    if item.category == Some(ItemCategory::Jewel)
        && (line.starts_with("Limited to:") || line.starts_with("Radius:"))
    {
        return true;
    }
    if let Some(rest) = line.strip_prefix("Stack Size:") {
        let mut parts = rest.split('/');
        if let (Some(cur), Some(max)) = (
            parts.next().and_then(parse_first_u32),
            parts.next().and_then(parse_first_u32),
        ) {
            item.stack_size = Some(StackSize { current: cur, max });
            return true;
        }
    }
    if is_gem && let Some(rest) = line.strip_prefix("Level:") {
        item.gem.level = parse_first_u32(rest);
        return true;
    }
    if let Some(rest) = line.strip_prefix("Spirit:") {
        if is_gem {
            item.gem.spirit_cost = parse_first_u32(rest);
        } else {
            item.armour.spirit = parse_first_u32(rest);
        }
        return true;
    }
    if let Some(rest) = line.strip_prefix("Waystone Tier:") {
        item.waystone.tier = parse_first_u32(rest);
        return true;
    }
    false
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_combat_property(line: &str, item: &mut ParsedItem) -> bool {
    if let Some(rest) = line.strip_prefix("Armour:") {
        item.armour.armour = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Evasion Rating:") {
        item.armour.evasion = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Energy Shield:") {
        item.armour.energy_shield = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Block chance:") {
        item.armour.block_chance = parse_first_f64(rest);
    } else if let Some(rest) = line.strip_prefix("Physical Damage:") {
        item.weapon.physical_damage = parse_damage_range(rest);
    } else if let Some(rest) = line.strip_prefix("Elemental Damage:") {
        item.weapon
            .elemental_damage
            .extend(rest.split(',').filter_map(parse_damage_range));
    } else if let Some(rest) = line
        .strip_prefix("Fire Damage:")
        .or_else(|| line.strip_prefix("Cold Damage:"))
        .or_else(|| line.strip_prefix("Lightning Damage:"))
    {
        if let Some(range) = parse_damage_range(rest) {
            item.weapon.elemental_damage.push(range);
        }
    } else if let Some(rest) = line.strip_prefix("Chaos Damage:") {
        item.weapon.chaos_damage = parse_damage_range(rest);
    } else if let Some(rest) = line.strip_prefix("Critical Hit Chance:") {
        item.weapon.crit_chance = parse_first_f64(rest);
    } else if let Some(rest) = line.strip_prefix("Attacks per Second:") {
        item.weapon.attacks_per_second = parse_first_f64(rest);
    } else if let Some(rest) = line.strip_prefix("Reload Time:") {
        item.weapon.reload_time = parse_first_f64(rest);
    } else {
        return false;
    }
    true
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_waystone_property(line: &str, item: &mut ParsedItem) -> bool {
    if let Some(rest) = line.strip_prefix("Monster Level:") {
        item.waystone.monster_level = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Revives Available:") {
        item.waystone.revives = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Monster Pack Size:") {
        item.waystone.pack_size = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Magic Monsters:") {
        item.waystone.magic_monsters = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Rare Monsters:") {
        item.waystone.rare_monsters = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Item Rarity:") {
        item.waystone.item_rarity = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Item Quantity:") {
        item.waystone.item_quantity = parse_first_u32(rest);
    } else if let Some(rest) = line.strip_prefix("Waystone Drop Chance:") {
        item.waystone.waystone_drop_chance = parse_first_u32(rest);
    } else {
        return false;
    }
    true
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_flask_or_charm_property(line: &str, item: &ParsedItem) -> bool {
    if !matches!(
        item.category,
        Some(ItemCategory::Charm | ItemCategory::Flask)
    ) {
        return false;
    }
    line.starts_with("Lasts ")
        || line.starts_with("Recovers ")
        || (line.starts_with("Consumes ") && line.contains("Charges"))
        || (line.starts_with("Currently has ") && line.contains("Charges"))
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_modifier_section(lines: &[&str]) -> bool {
    lines.iter().any(|l| {
        l.starts_with('{')
            || l.ends_with("(implicit)")
            || l.ends_with("(rune)")
            || l.ends_with("(enchant)")
            || l.ends_with("(fractured)")
            || l.ends_with("(desecrated)")
    })
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_flavor_text_section(lines: &[&str], item: &ParsedItem) -> bool {
    item.rarity == Some(Rarity::Unique)
        && item
            .modifiers
            .iter()
            .any(|m| m.origin != ModifierOrigin::Implicit)
        && !lines.iter().any(|l| l.starts_with('{'))
        && lines.iter().all(|l| {
            !l.contains('%')
                && !l.chars().any(|c| c.is_ascii_digit())
                && !l.starts_with("Adds ")
                && !l.starts_with("Grants ")
        })
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_modifier_section(lines: &[&str], stats: &StatDatabase, item: &mut ParsedItem) {
    let mut current_origin = ModifierOrigin::Explicit;
    let mut current_affix_slot: Option<AffixSlot> = None;
    let mut current_tier: Option<u32> = None;
    let mut current_name: Option<String> = None;
    let mut in_reminder = false;
    let mut pending: Vec<&str> = Vec::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            flush_mod_lines(
                &pending,
                current_origin,
                current_affix_slot,
                current_tier,
                current_name.as_deref(),
                stats,
                item,
            );
            pending.clear();
            item.has_advanced_mods = true;
            let (origin, affix_slot, tier, name) = parse_mod_info_line(trimmed);
            current_origin = origin;
            current_affix_slot = affix_slot;
            current_tier = tier;
            current_name = name;
            match affix_slot {
                Some(AffixSlot::Prefix) => {
                    *item.prefix_count.get_or_insert(0) += 1;
                    item.suffix_count.get_or_insert(0);
                }
                Some(AffixSlot::Suffix) => {
                    *item.suffix_count.get_or_insert(0) += 1;
                    item.prefix_count.get_or_insert(0);
                }
                None => {}
            }
            if origin == ModifierOrigin::Fractured {
                item.flags.fractured = true;
            } else if origin == ModifierOrigin::Desecrated {
                item.flags.desecrated = true;
            }
            continue;
        }
        if in_reminder {
            if trimmed.ends_with(')') {
                in_reminder = false;
            }
            continue;
        }
        if trimmed.starts_with('(') {
            flush_mod_lines(
                &pending,
                current_origin,
                current_affix_slot,
                current_tier,
                current_name.as_deref(),
                stats,
                item,
            );
            pending.clear();
            if !trimmed.ends_with(')') {
                in_reminder = true;
            }
            continue;
        }
        if is_non_mod_help_line(trimmed, item) {
            flush_mod_lines(
                &pending,
                current_origin,
                current_affix_slot,
                current_tier,
                current_name.as_deref(),
                stats,
                item,
            );
            pending.clear();
            continue;
        }
        pending.push(trimmed);
    }

    flush_mod_lines(
        &pending,
        current_origin,
        current_affix_slot,
        current_tier,
        current_name.as_deref(),
        stats,
        item,
    );
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn flush_mod_lines(
    buf: &[&str],
    default_origin: ModifierOrigin,
    default_affix_slot: Option<AffixSlot>,
    tier: Option<u32>,
    name: Option<&str>,
    stats: &StatDatabase,
    item: &mut ParsedItem,
) {
    let mut i = 0usize;
    while i < buf.len() {
        let base_inline = detect_inline_origin(buf[i]);
        let origin = base_inline.unwrap_or(default_origin);
        let affix_slot = if matches!(
            base_inline,
            Some(ModifierOrigin::Implicit | ModifierOrigin::Rune | ModifierOrigin::Enchant)
        ) {
            None
        } else {
            default_affix_slot
        };

        let mut matched_span = None;
        for span in [3usize, 2usize] {
            if i + span > buf.len() {
                continue;
            }
            let slice = &buf[i..i + span];
            if slice.iter().any(|l| detect_inline_origin(l) != base_inline) {
                continue;
            }
            let joined = join_multiline_mod(slice);
            if let Some(m) = stats.match_mod_text_with_context(&joined, origin, item.category) {
                matched_span = Some((span, slice.join(" "), m));
                break;
            }
        }

        if let Some((span, display_text, m)) = matched_span {
            push_parsed_modifier(origin, affix_slot, display_text, Some(&m), tier, name, item);
            i += span;
            continue;
        }

        let single = buf[i];
        let matched = stats.match_mod_text_with_context(single, origin, item.category);
        push_parsed_modifier(
            origin,
            affix_slot,
            single.to_owned(),
            matched.as_ref(),
            tier,
            name,
            item,
        );
        i += 1;
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn join_multiline_mod(lines: &[&str]) -> String {
    let mut unscalable = false;
    let mut parts = Vec::with_capacity(lines.len());
    for line in lines {
        let mut s = (*line).trim();
        for marker in [
            " — Unscalable Value",
            " - Unscalable Value",
            " (unscalable)",
        ] {
            if let Some(prefix) = s.strip_suffix(marker) {
                s = prefix.trim_end();
                unscalable = true;
                break;
            }
        }
        parts.push(s);
    }
    let mut joined = parts.join(" ");
    if unscalable {
        joined.push_str(" (unscalable)");
    }
    joined
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn push_parsed_modifier(
    origin: ModifierOrigin,
    affix_slot: Option<AffixSlot>,
    text: String,
    matched: Option<&crate::stats::StatMatch>,
    tier: Option<u32>,
    name: Option<&str>,
    item: &mut ParsedItem,
) {
    let (template, values, unscalable): (String, Vec<ModValue>, bool) = match matched {
        Some(m) => (m.template.clone(), m.values.clone(), m.unscalable),
        None => extract_mod_template(&text),
    };
    let stat_id = matched.map(|m| m.id.clone());
    let alt_stat_ids = matched.map_or_default(|m| m.alt_ids.clone());
    let stat_text = matched.map(|m| m.text.clone());

    if stat_id.is_none() {
        item.unparsed.push(text.clone());
    }
    if values.iter().any(|v| v.min.is_some() || v.max.is_some()) {
        item.has_advanced_mods = true;
    }
    item.modifiers.push(ParsedModifier {
        origin,
        affix_slot,
        text,
        template,
        values,
        tier,
        name: name.map(str::to_owned),
        stat_id,
        alt_stat_ids,
        stat_text,
        unscalable,
    });
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn is_non_mod_help_line(line: &str, item: &ParsedItem) -> bool {
    if (matches!(item.rarity, Some(Rarity::Currency | Rarity::Gem))
        || item.category == Some(ItemCategory::Jewel))
        && (line.starts_with("Right click")
            || line.starts_with("Shift click")
            || line.starts_with("Place into"))
    {
        return true;
    }
    matches!(
        item.category,
        Some(ItemCategory::Charm | ItemCategory::Flask)
    ) && (line.starts_with("Used automatically when")
        || line.starts_with("Right click to drink")
        || line.contains("Can only hold charges while in belt")
        || line.contains("Refill at Wells"))
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn detect_inline_origin(line: &str) -> Option<ModifierOrigin> {
    if line.ends_with("(implicit)") {
        Some(ModifierOrigin::Implicit)
    } else if line.ends_with("(rune)") || line.ends_with("(added rune)") {
        Some(ModifierOrigin::Rune)
    } else if line.ends_with("(enchant)") {
        Some(ModifierOrigin::Enchant)
    } else if line.ends_with("(fractured)") {
        Some(ModifierOrigin::Fractured)
    } else if line.ends_with("(desecrated)") {
        Some(ModifierOrigin::Desecrated)
    } else if line.ends_with("(crafted)") {
        Some(ModifierOrigin::Crafted)
    } else {
        None
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_mod_info_line(
    line: &str,
) -> (
    ModifierOrigin,
    Option<AffixSlot>,
    Option<u32>,
    Option<String>,
) {
    let inner = line
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(line)
        .trim();
    let head = inner.split('—').next().unwrap_or(inner).trim();

    let origin = if head.contains("Fractured") {
        ModifierOrigin::Fractured
    } else if head.contains("Desecrated") {
        ModifierOrigin::Desecrated
    } else if head.contains("Rune") {
        ModifierOrigin::Rune
    } else if head.contains("Implicit") {
        ModifierOrigin::Implicit
    } else if head.contains("Enchant") {
        ModifierOrigin::Enchant
    } else if head.contains("Corrupted") || head.contains("Corruption") {
        ModifierOrigin::Corrupted
    } else if head.contains("Crafted") {
        ModifierOrigin::Crafted
    } else if head.contains("Prefix") {
        ModifierOrigin::Prefix
    } else if head.contains("Suffix") {
        ModifierOrigin::Suffix
    } else {
        ModifierOrigin::Explicit
    };

    let affix_slot = if matches!(
        origin,
        ModifierOrigin::Implicit
            | ModifierOrigin::Rune
            | ModifierOrigin::Enchant
            | ModifierOrigin::Corrupted
    ) {
        None
    } else if head.contains("Prefix") {
        Some(AffixSlot::Prefix)
    } else if head.contains("Suffix") {
        Some(AffixSlot::Suffix)
    } else {
        None
    };

    let name = head
        .split_once('"')
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(n, _)| n.to_owned());

    let tier = head
        .split_once("Tier:")
        .and_then(|(_, rest)| parse_first_u32(rest));

    (origin, affix_slot, tier, name)
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_first_u32(raw: &str) -> Option<u32> {
    let digits: String = raw
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .filter(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u32>().ok()
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_first_f64(raw: &str) -> Option<f64> {
    let token: String = raw
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '-')
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if token.is_empty() {
        None
    } else {
        token.parse::<f64>().ok()
    }
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn parse_damage_range(raw: &str) -> Option<(f64, f64)> {
    let cleaned = raw.split_whitespace().next()?;
    let (lo_s, hi_s) = cleaned.split_once('-')?;
    let lo = lo_s.replace(',', "").parse::<f64>().ok()?;
    let hi = hi_s.replace(',', "").parse::<f64>().ok()?;
    Some((lo, hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_enfolding_dawn_advanced_variable_and_fixed_mods() {
        let raw = r"Item Class: Body Armours
Rarity: Unique
Enfolding Dawn
Pilgrim Vestments
--------
Armour: 48 (augmented)
Energy Shield: 31 (augmented)
--------
Item Level: 45
--------
{ Unique Modifier — Armour, Energy Shield }
93(50-100)% increased Armour and Energy Shield
{ Unique Modifier }
+100 to Spirit
{ Unique Modifier — Elemental, Fire, Cold, Lightning, Resistance }
+19(10-20)% to all Elemental Resistances
{ Unique Modifier — Mana }
Gain no inherent bonus from Intelligence — Unscalable Value
--------
The gleam of the night and howling teeth alike could not abate the rising of the sun.";

        let item = parse_item_default(raw).unwrap();
        assert_eq!(item.rarity, Some(Rarity::Unique));
        assert!(item.has_advanced_mods);
        assert_eq!(item.modifiers.len(), 4);

        let m_ar = &item.modifiers[0];
        assert!(m_ar.has_variable_roll());
        assert_eq!(m_ar.values[0].value, 93.0);
        assert_eq!(m_ar.values[0].min, Some(50.0));
        assert_eq!(m_ar.values[0].max, Some(100.0));

        let m_spirit = &item.modifiers[1];
        assert!(!m_spirit.has_variable_roll());
        assert!(m_spirit.is_fixed_roll());
        assert_eq!(m_spirit.values[0].value, 100.0);

        let m_res = &item.modifiers[2];
        assert!(m_res.has_variable_roll());
        assert_eq!(m_res.values[0].value, 19.0);
        assert_eq!(m_res.values[0].min, Some(10.0));
        assert_eq!(m_res.values[0].max, Some(20.0));

        let m_unscal = &item.modifiers[3];
        assert!(m_unscal.unscalable);
        assert!(!m_unscal.has_variable_roll());
    }

    #[test]
    fn parses_currency_descriptions_without_modifiers() {
        let cases = [
            r"Item Class: Stackable Currency
Rarity: Currency
Divine Orb
--------
Stack Size: 2/10
--------
Randomises the numeric values of modifiers on an item
--------
Right click this item then left click an item to apply it.
Shift click to unstack.",
            r"Item Class: Stackable Currency
Rarity: Currency
Artificer's Orb
--------
Stack Size: 5/20
--------
Adds an Augment Socket to a Martial Weapon or Armour
--------
Right click this item then left click an item to apply it.
Shift click to unstack.",
            r"Item Class: Stackable Currency
Rarity: Currency
Orb of Alchemy
--------
Stack Size: 10/20
--------
Upgrades a Normal or Magic item to a Rare item with 4 modifiers
--------
Right click this item then left click an item to apply it.
Shift click to unstack.",
        ];

        for raw in cases {
            let item = parse_item_default(raw).unwrap();
            assert_eq!(item.rarity, Some(Rarity::Currency));
            assert!(
                item.modifiers.is_empty(),
                "expected no modifiers for {:?}, got {:?}",
                item.base_type,
                item.modifiers
            );
            assert!(
                item.unparsed.is_empty(),
                "expected no unparsed lines for {:?}, got {:?}",
                item.base_type,
                item.unparsed
            );
        }
    }

    #[test]
    fn parses_legionstride_with_all_stats_resolved() {
        let raw = r"Item Class: Boots
Rarity: Unique
Legionstride
Rough Greaves
--------
Armour: 81 (augmented)
--------
Item Level: 53
--------
{ Unique Modifier — Armour }
+59(50-70) to Armour
{ Unique Modifier }
+63(50-70) to Stun Threshold
{ Unique Modifier }
+10% to Block chance
{ Unique Modifier }
-10 Physical damage taken from Projectile Attacks
{ Unique Modifier }
100% increased Block chance while Sprinting
{ Unique Modifier }
20% increased Movement Speed while Sprinting";

        let item = parse_item_default(raw).unwrap();
        assert_eq!(item.rarity, Some(Rarity::Unique));
        assert_eq!(item.modifiers.len(), 6);
        for m in &item.modifiers {
            assert!(
                m.stat_id.is_some(),
                "expected stat_id for modifier {:?}, got None",
                m.text
            );
        }
        assert!(item.modifiers[0].has_variable_roll());
        assert!(item.modifiers[1].has_variable_roll());
        assert!(!item.modifiers[2].has_variable_roll());
        assert!(!item.modifiers[3].has_variable_roll());
        assert!(!item.modifiers[4].has_variable_roll());
        assert!(!item.modifiers[5].has_variable_roll());
    }

    #[test]
    fn parses_byrnabas_belt_with_all_stats_resolved() {
        let raw = r"Item Class: Belts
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

        let item = parse_item_default(raw).unwrap();
        assert_eq!(item.modifiers.len(), 9);
        assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
        for m in &item.modifiers {
            assert!(
                m.stat_id.is_some(),
                "expected stat_id for modifier {:?}, got None",
                m.text
            );
        }
        assert_eq!(item.modifiers[0].origin, ModifierOrigin::Corrupted);
        assert_eq!(
            item.modifiers[0].stat_id.as_deref(),
            Some("enchant.stat_328541901")
        );
        assert_eq!(
            item.modifiers[2].stat_id.as_deref(),
            Some("implicit.stat_1416292992")
        );
        assert!(
            item.modifiers[3]
                .stat_id
                .as_deref()
                .is_some_and(|id| id.starts_with("skill.byrnabas_tornado_"))
        );
        assert_eq!(item.modifiers[3].values.len(), 1);
        assert!((item.modifiers[3].values[0].value - 17.0).abs() < f64::EPSILON);
        assert_eq!(
            item.modifiers[6].stat_id.as_deref(),
            Some("explicit.stat_4290456298")
        );
        assert_eq!(
            item.modifiers[8].stat_id.as_deref(),
            Some("explicit.stat_491899612")
        );
        assert!(item.modifiers[8].unscalable);
    }

    #[test]
    fn parses_multiline_unique_modifiers_into_single_entries() {
        let raw = r"Item Class: Staves
Rarity: Unique
Test Staff
Pyrophyte Staff
--------
Item Level: 75
--------
{ Unique Modifier }
Spells fire 2 additional Projectiles
Spells fire Projectiles in a circle
{ Unique Modifier }
Alternating every 5 seconds:
Take 15% more Damage from Hits
Take 15% more Damage over time";

        let item = parse_item_default(raw).unwrap();
        assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
        assert_eq!(item.modifiers.len(), 2);
        assert_eq!(
            item.modifiers[0].stat_id.as_deref(),
            Some("explicit.stat_1013492127")
        );
        assert_eq!(item.modifiers[0].values.len(), 1);
        assert!((item.modifiers[0].values[0].value - 2.0).abs() < f64::EPSILON);

        assert_eq!(
            item.modifiers[1].stat_id.as_deref(),
            Some("explicit.stat_258955603")
        );
    }

    #[test]
    fn tracks_affix_slots_and_empty_prefix_suffix_counts() {
        let rare = r"Item Class: Body Armours
Rarity: Rare
Test Plate
Slipstrike Vest
--------
Item Level: 80
--------
{ Prefix Modifier Tier: 1 — Life }
+100(90-109) to maximum Life
{ Fractured Prefix Modifier Tier: 2 — Defences }
+80(70-89)% increased Evasion and Energy Shield
{ Prefix Modifier Tier: 3 — Hybrid }
+30(25-35) to maximum Life
+15(12-18)% increased Evasion Rating
{ Suffix Modifier Tier: 2 — Resistance }
+38(36-40)% to Cold Resistance";

        let item = parse_item_default(rare).unwrap();
        assert_eq!(item.prefix_count, Some(3));
        assert_eq!(item.suffix_count, Some(1));
        assert_eq!(item.empty_prefix_count(), Some(0));
        assert_eq!(item.empty_suffix_count(), Some(2));
        assert_eq!(item.modifiers[0].affix_slot, Some(AffixSlot::Prefix));
        assert_eq!(item.modifiers[1].origin, ModifierOrigin::Fractured);
        assert_eq!(item.modifiers[1].affix_slot, Some(AffixSlot::Prefix));
        assert_eq!(item.modifiers[4].affix_slot, Some(AffixSlot::Suffix));

        let jewel = r"Item Class: Jewels
Rarity: Rare
Test Jewel
Sapphire
--------
Item Level: 75
--------
{ Prefix Modifier Tier: 1 }
+10(8-12)% increased Spell Damage
{ Suffix Modifier Tier: 2 }
+8(6-10)% increased Cast Speed";
        let jewel_item = parse_item_default(jewel).unwrap();
        assert_eq!(jewel_item.empty_prefix_count(), Some(1));
        assert_eq!(jewel_item.empty_suffix_count(), Some(1));

        let magic = r"Item Class: Boots
Rarity: Magic
Sprinter's Greaves
--------
Item Level: 60
--------
{ Prefix Modifier Tier: 1 }
30% increased Movement Speed";
        let magic_item = parse_item_default(magic).unwrap();
        assert_eq!(magic_item.prefix_count, Some(1));
        assert_eq!(magic_item.suffix_count, Some(0));
        assert_eq!(magic_item.empty_prefix_count(), Some(0));
        assert_eq!(magic_item.empty_suffix_count(), Some(1));

        let unique = r"Item Class: Belts
Rarity: Unique
Byrnabas
Wide Belt
--------
Item Level: 80
--------
{ Unique Modifier — Mana }
+58(40-60) to maximum Mana";
        let unique_item = parse_item_default(unique).unwrap();
        assert_eq!(unique_item.empty_prefix_count(), None);
        assert_eq!(unique_item.empty_suffix_count(), None);
    }

    #[test]
    fn parses_victory_hunger_and_blood_beam_fixed_value_implicits() {
        let sword_raw = r#"Item Class: Two Hand Swords
Rarity: Rare
Victory Hunger
Dread Longsword
--------
Physical Damage: 54-112
Critical Hit Chance: 5.00%
Attacks per Second: 1.42 (augmented)
--------
Requires: Level 61, 75 (unmet) Str, 53 (unmet) Dex
--------
Sockets: S 
--------
Item Level: 75
--------
{ Implicit Modifier }
Intimidate enemies in your Presence on kill
--------
{ Prefix Modifier "Reliable" (Tier: 8) — Attack }
+34(33-60) to Accuracy Rating
{ Suffix Modifier "of the Parched" (Tier: 4) — Mana, Physical, Attack }
Leeches 5.46(5-5.9)% of Physical Damage as Mana
{ Suffix Modifier "of the Gladiator" (Tier: 2) }
Causes 65(61-70)% increased Stun Buildup
{ Suffix Modifier "of Acclaim" (Tier: 4) — Attack, Speed }
18(17-19)% increased Attack Speed"#;

        let sword = parse_item_default(sword_raw).unwrap();
        assert!(sword.unparsed.is_empty(), "unparsed: {:?}", sword.unparsed);
        assert_eq!(sword.modifiers.len(), 5);
        assert_eq!(
            sword.modifiers[0].stat_id.as_deref(),
            Some("implicit.stat_3645995347")
        );
        assert!((sword.modifiers[0].values[0].value - 100.0).abs() < f64::EPSILON);
        assert_eq!(sword.modifiers[0].values[0].min, Some(100.0));
        assert_eq!(sword.modifiers[0].values[0].max, Some(100.0));
        for m in &sword.modifiers[1..] {
            assert!(m.stat_id.is_some(), "missing stat_id for {:?}", m.text);
        }

        let staff_raw = r#"Item Class: Quarterstaves
Rarity: Rare
Blood Beam
Aeonic Quarterstaff
--------
Physical Damage: 49-82
Critical Hit Chance: 10.00%
Attacks per Second: 1.43 (augmented)
--------
Requires: Level 61, 84 (unmet) Dex, 34 Int
--------
Item Level: 75
--------
{ Implicit Modifier — Caster, Curse }
You can apply an additional Curse
--------
{ Prefix Modifier "Unleashed" (Tier: 3) — Damage, Elemental, Fire, Cold, Lightning }
91(86-99)% increased Elemental Damage with Attacks
{ Suffix Modifier "of Ire" (Tier: 6) — Damage, Attack, Critical }
+11(10-11)% to Critical Damage Bonus
{ Suffix Modifier "of Valour" (Tier: 3) — Life }
Gain 52(41-53) Life per enemy killed
{ Suffix Modifier "of Ease" (Tier: 7) — Attack, Speed }
10(8-10)% increased Attack Speed"#;

        let staff = parse_item_default(staff_raw).unwrap();
        assert!(staff.unparsed.is_empty(), "unparsed: {:?}", staff.unparsed);
        assert_eq!(staff.modifiers.len(), 5);
        assert_eq!(
            staff.modifiers[0].stat_id.as_deref(),
            Some("implicit.stat_30642521")
        );
        assert!((staff.modifiers[0].values[0].value - 1.0).abs() < f64::EPSILON);
        assert_eq!(staff.modifiers[0].values[0].min, Some(1.0));
        assert_eq!(staff.modifiers[0].values[0].max, Some(1.0));
        for m in &staff.modifiers[1..] {
            assert!(m.stat_id.is_some(), "missing stat_id for {:?}", m.text);
        }
    }

    #[test]
    fn parses_demon_shelter_with_equipment_spirit_stat_id() {
        let raw = r#"Item Class: Body Armours
Rarity: Rare
Demon Shelter
Havoc Raiment
--------
Energy Shield: 207 (augmented)
--------
Requires: Level 61, 113 Int
--------
Item Level: 73
--------
{ Implicit Modifier }
Offering Skills have 27(20-30)% increased Buff effect
--------
{ Prefix Modifier "Archon's" (Tier: 2) — Energy Shield }
+22(21-25) to maximum Energy Shield
35(33-38)% increased Energy Shield
{ Prefix Modifier "Duchess'" (Tier: 3) }
+53(51-53) to Spirit
{ Suffix Modifier "of the Kiln" (Tier: 5) — Elemental, Fire, Resistance }
+23(21-25)% to Fire Resistance
{ Suffix Modifier "of the Augur" (Tier: 5) — Attribute }
+20(17-20) to Intelligence"#;

        let item = parse_item_default(raw).unwrap();
        assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
        assert_eq!(item.modifiers.len(), 6);
        let spirit = item
            .modifiers
            .iter()
            .find(|m| m.text.contains("to Spirit"))
            .unwrap();
        assert_eq!(spirit.stat_id.as_deref(), Some("explicit.stat_3981240776"));
        for m in &item.modifiers {
            assert!(m.stat_id.is_some(), "missing stat_id for {:?}", m.text);
        }
    }

    #[test]
    fn parses_eagle_spell_with_staff_more_spell_damage_stat_id() {
        let raw = r#"Item Class: Staves
Rarity: Rare
Eagle Spell
Voltaic Staff
--------
Requires: Level 59
--------
Sockets: S S 
--------
Item Level: 75
--------
Grants Skill: Level 16 Lightning Bolt
--------
{ Prefix Modifier "Destructive" (Tier: 4) — Damage, Elemental, Cold }
Gain 37(37-42)% of Damage as Extra Cold Damage
{ Prefix Modifier "Opalescent" (Tier: 5) — Mana }
+172(159-178) to maximum Mana
{ Prefix Modifier "Apprentice's" (Tier: 8) }
35(32-37)% more Spell Damage
{ Suffix Modifier "of the Virtuoso" (Tier: 1) — Attribute }
+31(31-33) to Intelligence"#;

        let item = parse_item_default(raw).unwrap();
        assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
        let spell = item
            .modifiers
            .iter()
            .find(|m| m.text.contains("more Spell Damage"))
            .unwrap();
        assert_eq!(spell.stat_id.as_deref(), Some("explicit.stat_2886964002"));
        for m in &item.modifiers {
            assert!(m.stat_id.is_some(), "missing stat_id for {:?}", m.text);
        }
    }

    #[test]
    fn parses_nascent_hope_unique_charm_without_property_or_usage_noise() {
        let raw = r#"Item Class: Charms
Rarity: Unique
Nascent Hope
Thawing Charm
--------
Lasts 3 Seconds
Consumes 40 of 40 Charges on use
Currently has 40 Charges
Grants Immunity to Freeze
--------
Requires: Level 12
--------
Item Level: 79
--------
{ Implicit Modifier }
Used when you become Frozen
--------
{ Unique Modifier }
25(20-25)% Chance to gain a charge when you kill an enemy
{ Unique Modifier — Charm }
Energy Shield Recharge starts on use — Unscalable Value
--------
"Even in the face of the Winter of the World,
life found a way. The Spirit always provides."
--------
Used automatically when condition is met. Can only hold charges while in belt. Refill at Wells or by killing monsters."#;

        let item = parse_item_default(raw).unwrap();
        assert_eq!(item.category, Some(ItemCategory::Charm));
        assert_eq!(item.name.as_deref(), Some("Nascent Hope"));
        assert_eq!(item.base_type.as_deref(), Some("Thawing Charm"));
        assert_eq!(item.item_level, Some(79));
        assert_eq!(item.requirements.level, Some(12));
        assert!(item.unparsed.is_empty(), "unparsed: {:?}", item.unparsed);
        assert_eq!(
            item.modifiers.len(),
            3,
            "unexpected modifiers: {:?}",
            item.modifiers
        );
        for m in &item.modifiers {
            assert!(m.stat_id.is_some(), "missing stat_id for {:?}", m.text);
        }

        let magic_charm = r"Item Class: Charms
Rarity: Magic
Thawing Charm of the Bear
--------
Lasts 3 Seconds
Consumes 40 of 40 Charges on use
Currently has 40 Charges
Grants Immunity to Freeze
--------
Item Level: 40
--------
Used when you become Frozen (implicit)
--------
Used automatically when condition is met. Can only hold charges while in belt. Refill at Wells or by killing monsters.";
        let magic = parse_item_default(magic_charm).unwrap();
        assert_eq!(magic.category, Some(ItemCategory::Charm));
        assert_eq!(
            magic.modifiers.len(),
            1,
            "unexpected magic charm modifiers: {:?}",
            magic.modifiers
        );
    }

    #[test]
    fn parses_catalyst_quality_amulet_and_jewel_properties_without_unknown_mods() {
        let amulet_raw = r"Item Class: Amulets
Rarity: Rare
Pandemonium Charm
Crimson Amulet
--------
Quality (Attack Modifiers): +40% (augmented)
--------
Requires: Level 60
--------
Item Level: 82
--------
{ Implicit Modifier }
4(2-4) Life Regeneration per second
--------
{ Prefix Modifier (Fractured) — Spirit }
+43(43-46) to Spirit
{ Suffix Modifier — Gem }
+3 to Level of all Melee Skills
--------
Fractured Item";

        let amulet = parse_item_default(amulet_raw).unwrap();
        assert_eq!(amulet.category, Some(ItemCategory::Amulet));
        assert_eq!(amulet.quality, Some(40));
        assert!(amulet.flags.fractured);
        assert_eq!(
            amulet.modifiers.len(),
            3,
            "unexpected amulet modifiers: {:?}",
            amulet.modifiers
        );
        for m in &amulet.modifiers {
            assert!(m.stat_id.is_some(), "missing stat_id for {:?}", m.text);
        }

        let jewel_raw = r"Item Class: Jewels
Rarity: Rare
Viper Eye
Emerald
--------
Limited to: 1
Radius: Medium
--------
Item Level: 78
--------
+10% to Cold Resistance
--------
Place into an allocated Jewel Socket on the Passive Skill Tree. Right click to remove from the Socket.";

        let jewel = parse_item_default(jewel_raw).unwrap();
        assert_eq!(jewel.category, Some(ItemCategory::Jewel));
        assert_eq!(
            jewel.modifiers.len(),
            1,
            "unexpected jewel modifiers: {:?}",
            jewel.modifiers
        );
        assert!(jewel.modifiers[0].stat_id.is_some());
    }
}
