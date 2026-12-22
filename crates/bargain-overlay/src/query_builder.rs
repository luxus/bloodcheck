//! Pure translation from `bargain_parser::ParsedItem` to `bargain_trade::TradeSearchRequest`.

use bargain_parser::{
    IMPLICIT_CANNOT_LOAD_AMMO_ID, ItemCategory, ParsedItem, Rarity, suggest_min_value,
};
use bargain_trade::{
    EquipmentFilters, FilterOption, FilterRange, FilterSection, MapFilters, MiscFilters,
    ReqFilters, TradeFilters, TradeQuery, TradeQueryFilters, TradeSearchRequest, TradeStatFilter,
    TradeStatGroup, TradeStatusFilter, TypeFilters,
};

const DEFAULT_MIN_TOLERANCE: f64 = 0.9;

/// Tri-state `trade2` corrupted filter (`misc_filters.filters.corrupted`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CorruptedFilter {
    #[default]
    Any,
    No,
    Yes,
}

impl CorruptedFilter {
    /// Maps the filter to its GGG `trade2` option identifier (`None` = any).
    #[must_use]
    pub const fn trade_option(self) -> Option<&'static str> {
        match self {
            Self::Any => None,
            Self::No => Some("false"),
            Self::Yes => Some("true"),
        }
    }
}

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
    pub dps_filter: Option<FilterRange>,
    pub pdps_filter: Option<FilterRange>,
    pub edps_filter: Option<FilterRange>,
    pub aps_filter: Option<FilterRange>,
    pub crit_filter: Option<FilterRange>,
    pub reload_filter: Option<FilterRange>,
    pub block_filter: Option<FilterRange>,
    pub rune_sockets_filter: Option<FilterRange>,
    pub waystone_tier: Option<FilterRange>,
    pub waystone_packsize: Option<FilterRange>,
    pub waystone_iir: Option<FilterRange>,
    pub waystone_revives: Option<FilterRange>,
    pub corrupted_filter: CorruptedFilter,
    pub collapse_sellers: bool,
    pub indexed_age: Option<String>,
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
            dps_filter: None,
            pdps_filter: None,
            edps_filter: None,
            aps_filter: None,
            crit_filter: None,
            reload_filter: None,
            block_filter: None,
            rune_sockets_filter: None,
            waystone_tier: None,
            waystone_packsize: None,
            waystone_iir: None,
            waystone_revives: None,
            corrupted_filter: CorruptedFilter::Any,
            collapse_sellers: true,
            indexed_age: None,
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
    let modifiable = item.is_modifiable();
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
        ilvl_filter: match item.rarity {
            Some(Rarity::Normal) => item.item_level.map(|lvl| FilterRange {
                min: Some(f64::from(lvl)),
                max: None,
            }),
            Some(Rarity::Magic) => {
                item.item_level
                    .filter(|&lvl| lvl >= 78)
                    .map(|lvl| FilterRange {
                        min: Some(f64::from(lvl)),
                        max: None,
                    })
            }
            _ => None,
        },
        armour_filter: min_range(item.armour.armour_q20(item.quality, modifiable)),
        evasion_filter: min_range(item.armour.evasion_q20(item.quality, modifiable)),
        energy_shield_filter: min_range(item.armour.energy_shield_q20(item.quality, modifiable)),
        dps_filter: item
            .weapon
            .total_dps_q20(item.quality, modifiable)
            .map(|dps| FilterRange {
                min: Some(suggest_min_value(dps, tol)),
                max: None,
            }),
        waystone_tier: item.waystone.tier.map(|tier| FilterRange {
            min: Some(f64::from(tier)),
            max: Some(f64::from(tier)),
        }),
        corrupted_filter: if item.flags.corrupted {
            CorruptedFilter::Yes
        } else {
            CorruptedFilter::Any
        },
        collapse_sellers: true,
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
                .and_then(ItemCategory::trade_category_id)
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
    let map_filters = build_map_filters(item_filters);
    let misc_filters = build_misc_filters(item, item_filters.corrupted_filter);
    let trade_filters = build_trade_query_filters(item_filters);
    let stats = build_stat_groups(item, mod_filters);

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
            trade_filters,
        },
    })
}

fn build_stat_groups(item: &ParsedItem, mod_filters: &[ModFilterSpec]) -> Vec<TradeStatGroup> {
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
    let mut has_cannot_load_ammo = false;

    for m in mod_filters {
        if m.stat_id.is_empty() {
            continue;
        }
        if m.stat_id == IMPLICIT_CANNOT_LOAD_AMMO_ID
            || m.alt_stat_ids
                .iter()
                .any(|alt| alt == IMPLICIT_CANNOT_LOAD_AMMO_ID)
        {
            has_cannot_load_ammo = true;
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

    if item.category == Some(ItemCategory::Crossbow)
        && !item
            .base_type
            .as_deref()
            .is_some_and(|b| b.eq_ignore_ascii_case("Trarthan Cannon"))
        && !has_cannot_load_ammo
    {
        not_filters.push(TradeStatFilter {
            id: IMPLICIT_CANNOT_LOAD_AMMO_ID.to_owned(),
            value: None,
            disabled: false,
        });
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
    f: &ItemFilterSpec,
) -> Option<FilterSection<EquipmentFilters>> {
    let spirit = if f.match_spirit {
        item.armour.spirit.map(|v| FilterRange {
            min: Some(f64::from(v)),
            max: None,
        })
    } else {
        None
    };

    let any_set = f.dps_filter.is_some()
        || f.pdps_filter.is_some()
        || f.edps_filter.is_some()
        || f.aps_filter.is_some()
        || f.crit_filter.is_some()
        || f.reload_filter.is_some()
        || f.armour_filter.is_some()
        || f.evasion_filter.is_some()
        || f.energy_shield_filter.is_some()
        || f.block_filter.is_some()
        || spirit.is_some()
        || f.rune_sockets_filter.is_some();

    if !any_set {
        return None;
    }

    Some(FilterSection {
        filters: EquipmentFilters {
            dps: f.dps_filter,
            pdps: f.pdps_filter,
            edps: f.edps_filter,
            aps: f.aps_filter,
            crit: f.crit_filter,
            reload_time: f.reload_filter,
            ar: f.armour_filter,
            ev: f.evasion_filter,
            es: f.energy_shield_filter,
            block: f.block_filter,
            spirit,
            rune_sockets: f.rune_sockets_filter,
        },
    })
}

fn build_map_filters(f: &ItemFilterSpec) -> Option<FilterSection<MapFilters>> {
    if f.waystone_tier.is_none()
        && f.waystone_packsize.is_none()
        && f.waystone_iir.is_none()
        && f.waystone_revives.is_none()
    {
        return None;
    }
    Some(FilterSection {
        filters: MapFilters {
            map_tier: f.waystone_tier,
            map_packsize: f.waystone_packsize,
            map_iir: f.waystone_iir,
            map_revives: f.waystone_revives,
            ..MapFilters::default()
        },
    })
}

fn build_misc_filters(
    item: &ParsedItem,
    corrupted_filter: CorruptedFilter,
) -> Option<FilterSection<MiscFilters>> {
    let corrupted = corrupted_filter.trade_option().map(|opt| FilterOption {
        option: opt.to_owned(),
    });
    let is_non_unique_gear = matches!(
        item.rarity,
        Some(Rarity::Normal | Rarity::Magic | Rarity::Rare)
    );
    let mirrored = if item.flags.mirrored {
        Some(FilterOption {
            option: "true".to_owned(),
        })
    } else if is_non_unique_gear {
        Some(FilterOption {
            option: "false".to_owned(),
        })
    } else {
        None
    };
    let sanctified = if item.flags.sanctified {
        Some(FilterOption {
            option: "true".to_owned(),
        })
    } else if is_non_unique_gear {
        Some(FilterOption {
            option: "false".to_owned(),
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

fn build_trade_query_filters(f: &ItemFilterSpec) -> Option<FilterSection<TradeQueryFilters>> {
    let collapse = f.collapse_sellers.then(|| FilterOption {
        option: "true".to_owned(),
    });
    let indexed = f
        .indexed_age
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| FilterOption {
            option: s.to_owned(),
        });
    if collapse.is_none() && indexed.is_none() {
        return None;
    }
    Some(FilterSection {
        filters: TradeQueryFilters { collapse, indexed },
    })
}
