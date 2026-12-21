//! Pure translation from `bargain_parser::ParsedItem` to `bargain_trade::TradeSearchRequest`.

use bargain_parser::{ParsedItem, Rarity, suggest_min_value};
use bargain_trade::{
    EquipmentFilters, FilterOption, FilterRange, FilterSection, MapFilters, MiscFilters,
    ReqFilters, TradeFilters, TradeQuery, TradeSearchRequest, TradeStatFilter, TradeStatGroup,
    TradeStatusFilter, TypeFilters,
};

const DEFAULT_MIN_TOLERANCE: f64 = 0.9;

/// `trade2` item rarity filter option (`type_filters.filters.rarity`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RarityFilter {
    #[default]
    Any,
    NonUnique,
    Normal,
    Magic,
    Rare,
    Unique,
}

impl RarityFilter {
    /// Picks the conservative default rarity filter for a parsed item.
    #[must_use]
    pub const fn default_for_rarity(rarity: Option<Rarity>) -> Self {
        match rarity {
            Some(Rarity::Unique) => Self::Unique,
            Some(Rarity::Normal) => Self::Normal,
            Some(Rarity::Magic | Rarity::Rare) => Self::NonUnique,
            _ => Self::Any,
        }
    }

    /// Maps the filter to its GGG `trade2` option identifier (`None` = any rarity).
    #[must_use]
    pub const fn trade_option(self) -> Option<&'static str> {
        match self {
            Self::Any => None,
            Self::NonUnique => Some("nonunique"),
            Self::Normal => Some("normal"),
            Self::Magic => Some("magic"),
            Self::Rare => Some("rare"),
            Self::Unique => Some("unique"),
        }
    }
}

/// Item-level filter toggles controlled from the overlay UI.
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent orthogonal filter toggles in the price-check header"
)]
#[derive(Clone, Debug, PartialEq)]
pub struct ItemFilterSpec {
    pub listing_status: String,
    pub rarity_filter: RarityFilter,
    pub match_base_type: bool,
    pub ilvl_filter: Option<FilterRange>,
    pub req_lvl_filter: Option<FilterRange>,
    pub armour_filter: Option<FilterRange>,
    pub evasion_filter: Option<FilterRange>,
    pub energy_shield_filter: Option<FilterRange>,
    pub match_spirit: bool,
    pub match_dps: bool,
    pub match_corrupted: bool,
    pub min_roll_tolerance: f64,
}

impl Default for ItemFilterSpec {
    fn default() -> Self {
        Self {
            listing_status: "securable".to_owned(),
            rarity_filter: RarityFilter::Any,
            match_base_type: true,
            ilvl_filter: None,
            req_lvl_filter: None,
            armour_filter: None,
            evasion_filter: None,
            energy_shield_filter: None,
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
    pub alt_stat_ids: Vec<String>,
    pub mode: ModFilterMode,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Builds a conservative `trade2` search request from a parsed PoE 2 item.
#[must_use]
pub fn build_search_request(item: &ParsedItem) -> TradeSearchRequest {
    let tol = DEFAULT_MIN_TOLERANCE;
    let min_range = |v: Option<u32>| {
        v.filter(|&x| x > 0).map(|x| FilterRange {
            min: Some(suggest_min_value(f64::from(x), tol)),
            max: None,
        })
    };
    let item_filters = ItemFilterSpec {
        rarity_filter: RarityFilter::default_for_rarity(item.rarity),
        match_base_type: matches!(
            item.rarity,
            Some(Rarity::Unique | Rarity::Normal | Rarity::Currency | Rarity::Gem)
        ),
        ilvl_filter: item.item_level.map(|lvl| FilterRange {
            min: Some(f64::from(lvl)),
            max: None,
        }),
        armour_filter: min_range(item.armour.armour),
        evasion_filter: min_range(item.armour.evasion),
        energy_shield_filter: min_range(item.armour.energy_shield),
        ..ItemFilterSpec::default()
    };

    let mod_filters: Vec<ModFilterSpec> = item
        .modifiers
        .iter()
        .filter_map(|m| {
            let id = m.stat_id.as_ref()?;
            let normalize_explicit = |raw: &str| {
                raw.strip_prefix("fractured.")
                    .or_else(|| raw.strip_prefix("desecrated."))
                    .or_else(|| raw.strip_prefix("crafted."))
                    .map_or_else(|| raw.to_owned(), |rest| format!("explicit.{rest}"))
            };
            let stat_id = normalize_explicit(id);
            let mut alt_stat_ids = Vec::new();
            for raw_alt in &m.alt_stat_ids {
                let norm = normalize_explicit(raw_alt);
                if !norm.is_empty() && norm != stat_id && !alt_stat_ids.contains(&norm) {
                    alt_stat_ids.push(norm);
                }
            }
            let min = m
                .values
                .first()
                .map(|v| suggest_min_value(v.value, item_filters.min_roll_tolerance));
            Some(ModFilterSpec {
                stat_id,
                alt_stat_ids,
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
            rarity: item_filters
                .rarity_filter
                .trade_option()
                .map(|opt| FilterOption {
                    option: opt.to_owned(),
                }),
            ilvl: item_filters.ilvl_filter,
            quality: None,
        },
    });

    let req_filters = item_filters.req_lvl_filter.map(|lvl| FilterSection {
        filters: ReqFilters {
            lvl: Some(lvl),
            ..ReqFilters::default()
        },
    });

    let equipment_filters = build_equipment_filters(item, item_filters);

    let map_filters = item.waystone.tier.map(|tier| FilterSection {
        filters: MapFilters {
            map_tier: Some(FilterRange {
                min: Some(f64::from(tier)),
                max: Some(f64::from(tier)),
            }),
            ..MapFilters::default()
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
            req_filters,
            map_filters,
            misc_filters,
            trade_filters: None,
        },
    })
}

fn build_stat_groups(mod_filters: &[ModFilterSpec]) -> Vec<TradeStatGroup> {
    let make_filter = |id: &str, m: &ModFilterSpec, disabled: bool| {
        let value = if m.min.is_some() || m.max.is_some() {
            Some(FilterRange {
                min: m.min,
                max: m.max,
            })
        } else {
            None
        };
        TradeStatFilter {
            id: id.to_owned(),
            value,
            disabled,
        }
    };

    let mut and_filters = Vec::new();
    let mut count_groups = Vec::new();
    let mut not_filters = Vec::new();

    for m in mod_filters {
        if m.stat_id.is_empty() {
            continue;
        }
        let mut all_ids = vec![m.stat_id.as_str()];
        for alt in &m.alt_stat_ids {
            if !alt.is_empty() && !all_ids.contains(&alt.as_str()) {
                all_ids.push(alt.as_str());
            }
        }
        match m.mode {
            ModFilterMode::Exclude => {
                for id in all_ids {
                    not_filters.push(make_filter(id, m, false));
                }
            }
            ModFilterMode::Include | ModFilterMode::Off => {
                let disabled = m.mode == ModFilterMode::Off;
                if all_ids.len() == 1 {
                    and_filters.push(make_filter(all_ids[0], m, disabled));
                } else {
                    count_groups.push(TradeStatGroup {
                        group_type: "count".to_owned(),
                        value: Some(FilterRange {
                            min: Some(1.0),
                            max: None,
                        }),
                        filters: all_ids
                            .into_iter()
                            .map(|id| make_filter(id, m, false))
                            .collect(),
                        disabled,
                    });
                }
            }
        }
    }

    let mut stats = Vec::new();
    if !and_filters.is_empty() {
        stats.push(TradeStatGroup {
            group_type: "and".to_owned(),
            value: None,
            filters: and_filters,
            disabled: false,
        });
    }
    stats.extend(count_groups);
    if !not_filters.is_empty() {
        stats.push(TradeStatGroup {
            group_type: "not".to_owned(),
            value: None,
            filters: not_filters,
            disabled: false,
        });
    }
    stats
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
    let ar = item_filters.armour_filter;
    let ev = item_filters.evasion_filter;
    let es = item_filters.energy_shield_filter;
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
            ar,
            ev,
            es,
            spirit,
            ..EquipmentFilters::default()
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
            ..MiscFilters::default()
        },
    })
}
