//! Pure translation from `bargain_parser::ParsedItem` to `bargain_trade::TradeSearchRequest`.

use bargain_parser::{ParsedItem, Rarity, suggest_min_value};
use bargain_trade::{
    EquipmentFilters, FilterOption, FilterRange, FilterSection, MapFilters, MiscFilters,
    TradeFilters, TradeQuery, TradeSearchRequest, TradeStatFilter, TradeStatGroup,
    TradeStatusFilter, TypeFilters,
};

const DEFAULT_MIN_TOLERANCE: f64 = 0.9;

/// Item-level filter toggles controlled from the overlay UI.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent orthogonal filter toggles in the price-check header"
)]
#[derive(Clone, Debug, PartialEq)]
pub struct ItemFilterSpec {
    pub listing_status: String,
    pub match_base_type: bool,
    pub match_ilvl: bool,
    pub armour_mode: ModFilterMode,
    pub evasion_mode: ModFilterMode,
    pub energy_shield_mode: ModFilterMode,
    pub match_spirit: bool,
    pub match_dps: bool,
    pub match_corrupted: bool,
    pub min_roll_tolerance: f64,
}

impl Default for ItemFilterSpec {
    fn default() -> Self {
        Self {
            listing_status: "securable".to_owned(),
            match_base_type: true,
            match_ilvl: true,
            armour_mode: ModFilterMode::Off,
            evasion_mode: ModFilterMode::Off,
            energy_shield_mode: ModFilterMode::Off,
            match_spirit: true,
            match_dps: true,
            match_corrupted: true,
            min_roll_tolerance: DEFAULT_MIN_TOLERANCE,
        }
    }
}

/// Three-state filter mode for a modifier row (`Off`, `Include` in `AND`, `Exclude` in `NOT`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModFilterMode {
    #[default]
    Off,
    Include,
    Exclude,
}

/// Per-modifier filter specification produced from interactive mod rows.
#[derive(Clone, Debug, PartialEq)]
pub struct ModFilterSpec {
    pub stat_id: String,
    pub mode: ModFilterMode,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Builds a conservative `trade2` search request from a parsed PoE 2 item.
#[must_use]
pub fn build_search_request(item: &ParsedItem) -> TradeSearchRequest {
    let item_filters = ItemFilterSpec {
        match_base_type: matches!(
            item.rarity,
            Some(Rarity::Unique | Rarity::Normal | Rarity::Currency | Rarity::Gem)
        ),
        armour_mode: if item.armour.armour.is_some_and(|v| v > 0) {
            ModFilterMode::Include
        } else {
            ModFilterMode::Off
        },
        evasion_mode: if item.armour.evasion.is_some_and(|v| v > 0) {
            ModFilterMode::Include
        } else {
            ModFilterMode::Off
        },
        energy_shield_mode: if item.armour.energy_shield.is_some_and(|v| v > 0) {
            ModFilterMode::Include
        } else {
            ModFilterMode::Off
        },
        ..ItemFilterSpec::default()
    };

    let mod_filters: Vec<ModFilterSpec> = item
        .modifiers
        .iter()
        .filter_map(|m| {
            let id = m.stat_id.as_ref()?;
            let min = m
                .values
                .first()
                .map(|v| suggest_min_value(v.value, item_filters.min_roll_tolerance));
            Some(ModFilterSpec {
                stat_id: id.clone(),
                mode: ModFilterMode::Include,
                min,
                max: None,
            })
        })
        .collect();

    build_search_request_with_filters(item, &item_filters, &mod_filters)
}

/// Builds a `trade2` search request honoring explicit item-level and modifier filter selections.
#[must_use]
pub fn build_search_request_with_filters(
    item: &ParsedItem,
    item_filters: &ItemFilterSpec,
    mod_filters: &[ModFilterSpec],
) -> TradeSearchRequest {
    let name = if matches!(item.rarity, Some(Rarity::Unique)) {
        item.name.clone()
    } else {
        None
    };

    let item_type = if item_filters.match_base_type {
        item.base_type.clone()
    } else {
        None
    };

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
            ilvl: if item_filters.match_ilvl {
                item.item_level.map(|lvl| FilterRange {
                    min: Some(f64::from(lvl)),
                    max: None,
                })
            } else {
                None
            },
            quality: None,
        },
    });

    let equipment_filters = build_equipment_filters(item, item_filters);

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

    let misc_filters = build_misc_filters(item, item_filters.match_corrupted);

    let stats = build_stat_groups(mod_filters);

    TradeSearchRequest::by_price_asc(TradeQuery {
        status: TradeStatusFilter {
            option: item_filters.listing_status.clone(),
        },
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

fn build_stat_groups(mod_filters: &[ModFilterSpec]) -> Vec<TradeStatGroup> {
    let to_trade_filter = |m: &ModFilterSpec| {
        let value = if m.min.is_some() || m.max.is_some() {
            Some(FilterRange {
                min: m.min,
                max: m.max,
            })
        } else {
            None
        };
        TradeStatFilter {
            id: m.stat_id.clone(),
            value,
            disabled: false,
        }
    };

    let and_filters: Vec<TradeStatFilter> = mod_filters
        .iter()
        .filter(|m| m.mode == ModFilterMode::Include && !m.stat_id.is_empty())
        .map(to_trade_filter)
        .collect();
    let not_filters: Vec<TradeStatFilter> = mod_filters
        .iter()
        .filter(|m| m.mode == ModFilterMode::Exclude && !m.stat_id.is_empty())
        .map(to_trade_filter)
        .collect();

    let mut stats = Vec::new();
    if !and_filters.is_empty() {
        stats.push(TradeStatGroup {
            group_type: "and".to_owned(),
            filters: and_filters,
            disabled: false,
        });
    }
    if !not_filters.is_empty() {
        stats.push(TradeStatGroup {
            group_type: "not".to_owned(),
            filters: not_filters,
            disabled: false,
        });
    }
    stats
}

fn defence_filter_range(
    mode: ModFilterMode,
    item_value: Option<u32>,
    tol: f64,
) -> Option<FilterRange> {
    match mode {
        ModFilterMode::Off => None,
        ModFilterMode::Include => {
            let min = item_value
                .filter(|&v| v > 0)
                .map_or(1.0, |v| suggest_min_value(f64::from(v), tol));
            Some(FilterRange {
                min: Some(min),
                max: None,
            })
        }
        ModFilterMode::Exclude => Some(FilterRange {
            min: None,
            max: Some(0.0),
        }),
    }
}

fn build_equipment_filters(
    item: &ParsedItem,
    item_filters: &ItemFilterSpec,
) -> Option<FilterSection<EquipmentFilters>> {
    let tolerance = item_filters.min_roll_tolerance;
    let tol = if tolerance.is_finite() {
        tolerance.clamp(0.5, 1.0)
    } else {
        DEFAULT_MIN_TOLERANCE
    };

    let dps = if item_filters.match_dps {
        item.weapon.total_dps().map(|v| FilterRange {
            min: Some(suggest_min_value(v, tol)),
            max: None,
        })
    } else {
        None
    };
    let ar = defence_filter_range(item_filters.armour_mode, item.armour.armour, tol);
    let ev = defence_filter_range(item_filters.evasion_mode, item.armour.evasion, tol);
    let es = defence_filter_range(
        item_filters.energy_shield_mode,
        item.armour.energy_shield,
        tol,
    );
    let spirit = if item_filters.match_spirit {
        item.armour.spirit.map(|v| FilterRange {
            min: Some(f64::from(v)),
            max: None,
        })
    } else {
        None
    };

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

fn build_misc_filters(
    item: &ParsedItem,
    match_corrupted: bool,
) -> Option<FilterSection<MiscFilters>> {
    let corrupted = if match_corrupted && item.flags.corrupted {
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
