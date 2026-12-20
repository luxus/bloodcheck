//! Pure translation from `bargain_parser::ParsedItem` to `bargain_trade::TradeSearchRequest`.

use bargain_parser::{ParsedItem, Rarity, suggest_min_value};
use bargain_trade::{
    EquipmentFilters, FilterOption, FilterRange, FilterSection, MapFilters, MiscFilters,
    TradeFilters, TradeQuery, TradeSearchRequest, TradeStatFilter, TradeStatGroup,
    TradeStatusFilter, TypeFilters,
};

const DEFAULT_MIN_TOLERANCE: f64 = 0.9;

/// Builds a conservative `trade2` search request from a parsed PoE 2 item.
#[must_use]
pub fn build_search_request(item: &ParsedItem) -> TradeSearchRequest {
    let mut name = None;
    let mut item_type = None;

    match item.rarity {
        Some(Rarity::Unique) => {
            name.clone_from(&item.name);
            item_type.clone_from(&item.base_type);
        }
        Some(Rarity::Normal | Rarity::Currency | Rarity::Gem) => {
            item_type.clone_from(&item.base_type);
        }
        _ => {}
    }

    let type_filters = Some(FilterSection {
        filters: TypeFilters {
            category: item
                .category
                .and_then(bargain_parser::ItemCategory::trade_category_id)
                .map(|id| FilterOption {
                    option: id.to_owned(),
                }),
            rarity: item.rarity.and_then(|r| match r {
                Rarity::Unique => Some(FilterOption {
                    option: "unique".to_owned(),
                }),
                Rarity::Rare | Rarity::Magic | Rarity::Normal => Some(FilterOption {
                    option: "nonunique".to_owned(),
                }),
                _ => None,
            }),
            ilvl: item.item_level.map(|lvl| FilterRange {
                min: Some(f64::from(lvl)),
                max: None,
            }),
            quality: None,
        },
    });

    let equipment_filters = build_equipment_filters(item);
    let map_filters = item.waystone.tier.map(|tier| FilterSection {
        filters: MapFilters {
            map_tier: Some(FilterRange {
                min: Some(f64::from(tier)),
                max: Some(f64::from(tier)),
            }),
            map_packsize: None,
            map_iir: None,
        },
    });

    let misc_filters = build_misc_filters(item);

    let stat_filters: Vec<TradeStatFilter> = item
        .modifiers
        .iter()
        .filter_map(|m| {
            let id = m.stat_id.as_ref()?;
            let value = m.values.first().map(|v| FilterRange {
                min: Some(suggest_min_value(v.value, DEFAULT_MIN_TOLERANCE)),
                max: None,
            });
            Some(TradeStatFilter {
                id: id.clone(),
                value,
                disabled: false,
            })
        })
        .collect();

    let stats = if stat_filters.is_empty() {
        Vec::new()
    } else {
        vec![TradeStatGroup {
            group_type: "and".to_owned(),
            filters: stat_filters,
            disabled: false,
        }]
    };

    TradeSearchRequest::by_price_asc(TradeQuery {
        status: TradeStatusFilter::default(),
        name,
        item_type,
        stats,
        filters: TradeFilters {
            type_filters,
            equipment_filters,
            req_filters: None,
            map_filters,
            misc_filters,
        },
    })
}

fn build_equipment_filters(item: &ParsedItem) -> Option<FilterSection<EquipmentFilters>> {
    let dps = item.weapon.total_dps().map(|v| FilterRange {
        min: Some(suggest_min_value(v, DEFAULT_MIN_TOLERANCE)),
        max: None,
    });
    let ev = item.armour.evasion.map(|v| FilterRange {
        min: Some(suggest_min_value(f64::from(v), DEFAULT_MIN_TOLERANCE)),
        max: None,
    });
    let ar = item.armour.armour.map(|v| FilterRange {
        min: Some(suggest_min_value(f64::from(v), DEFAULT_MIN_TOLERANCE)),
        max: None,
    });
    let es = item.armour.energy_shield.map(|v| FilterRange {
        min: Some(suggest_min_value(f64::from(v), DEFAULT_MIN_TOLERANCE)),
        max: None,
    });
    let spirit = item.armour.spirit.map(|v| FilterRange {
        min: Some(f64::from(v)),
        max: None,
    });

    if dps.is_none() && ev.is_none() && ar.is_none() && es.is_none() && spirit.is_none() {
        return None;
    }

    Some(FilterSection {
        filters: EquipmentFilters {
            dps,
            pdps: None,
            edps: None,
            ar,
            ev,
            es,
            spirit,
            rune_sockets: None,
        },
    })
}

fn build_misc_filters(item: &ParsedItem) -> Option<FilterSection<MiscFilters>> {
    let corrupted = if item.flags.corrupted {
        Some(FilterOption {
            option: "true".to_owned(),
        })
    } else {
        None
    };
    let mirrored = if item.flags.mirrored {
        Some(FilterOption {
            option: "true".to_owned(),
        })
    } else {
        None
    };
    let sanctified = if item.flags.sanctified {
        Some(FilterOption {
            option: "true".to_owned(),
        })
    } else {
        None
    };
    let gem_level = item.gem.level.map(|lvl| FilterRange {
        min: Some(f64::from(lvl)),
        max: None,
    });

    if corrupted.is_none() && mirrored.is_none() && sanctified.is_none() && gem_level.is_none() {
        return None;
    }

    Some(FilterSection {
        filters: MiscFilters {
            corrupted,
            mirrored,
            sanctified,
            gem_level,
        },
    })
}
