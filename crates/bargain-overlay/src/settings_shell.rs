//! Settings window shell with a collapsible icon-rail sidebar (`212pt` ↔ `56pt`).

use anomaly_rune_ui::{PANEL_INSET, PANEL_RADIUS, Paint, SIDEBAR_SPRING, SurfaceLevel};
use rune::{
    Anim, Current, El, ScrollFade, ScrollSpec, Spring, Transition, col, el, icon, row, spacer, text,
};

use crate::icons;
use crate::macros::SettingsTab;
use crate::state::AppState;
use crate::themes::themed_surface;

const EXPANDED_W: f32 = 212.0;
const COLLAPSED_W: f32 = 56.0;
const TOGGLE_SIZE: f32 = 28.0;
const NAV_ITEM_H: f32 = 34.0;
const RAIL_ICON_BTN: f32 = 36.0;

const SETTINGS_TABS: [SettingsTab; 4] = [
    SettingsTab::General,
    SettingsTab::Shortcuts,
    SettingsTab::ChatCommands,
    SettingsTab::RegexHotkeys,
];

/// Renders the responsive Settings shell with an icon-rail collapsible sidebar.
#[must_use]
pub fn render_settings_shell(state: &AppState, body: El, p: Paint) -> El {
    if p.layout.compact_nav {
        build_compact(state, body, p)
    } else {
        build_desktop(state, body, p)
    }
}

fn build_compact(state: &AppState, body: El, p: Paint) -> El {
    let mut tabs = row()
        .key("compact-nav")
        .role("list")
        .w_full()
        .gap(4.0)
        .center_y()
        .scroll_x()
        .scroll_x_wheel(true);
    for tab in [
        SettingsTab::General,
        SettingsTab::Shortcuts,
        SettingsTab::ChatCommands,
        SettingsTab::RegexHotkeys,
        SettingsTab::Account,
    ] {
        tabs = tabs.child(compact_tab_pill(state, tab, p));
    }

    let pane = themed_surface(
        col()
            .key("panel")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .min_h(0.0)
            .clip_soft(0.0)
            .child(scroll_body(p, "body", body)),
        p,
        SurfaceLevel::Panel,
        PANEL_RADIUS,
    )
    .mx(PANEL_INSET)
    .mb(PANEL_INSET);

    col()
        .key("window")
        .role("window")
        .fill(p.k.c.bg_deep)
        .w_full()
        .h_full()
        .hover_motion_within(Anim::INSTANT, Anim::INSTANT)
        .child(
            el().key("topbar")
                .role("navigation")
                .w_full()
                .px(PANEL_INSET)
                .py(PANEL_INSET)
                .child(tabs),
        )
        .child(pane)
}

fn build_desktop(state: &AppState, body: El, p: Paint) -> El {
    let open = state.sidebar.open;
    let sidebar_w = if open { EXPANDED_W } else { COLLAPSED_W };

    let sidebar_inner = if open {
        expanded_sidebar(state, p)
    } else {
        collapsed_rail(state, p)
    };

    let sidebar = el()
        .key("sidebar")
        .role("navigation")
        .w(sidebar_w)
        .h_full()
        .clip_soft(0.0)
        .motion(SIDEBAR_SPRING)
        .child(sidebar_inner);

    let pane = themed_surface(
        col()
            .key("panel")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .min_h(0.0)
            .clip_soft(0.0)
            .child(scroll_body(p, "body", body)),
        p,
        SurfaceLevel::Panel,
        PANEL_RADIUS,
    )
    .ml(if open { PANEL_INSET } else { 4.0 })
    .mt(PANEL_INSET)
    .mr(PANEL_INSET)
    .mb(PANEL_INSET);

    row()
        .key("window")
        .role("window")
        .fill(p.k.c.bg_deep)
        .w_full()
        .h_full()
        .hover_motion_within(Anim::INSTANT, Anim::INSTANT)
        .child(sidebar)
        .child(pane)
}

fn expanded_sidebar(state: &AppState, p: Paint) -> El {
    let brand = col()
        .key("settings-brand")
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(text("bargain_poe2").font(p.headline()).color(p.text()))
        .child(text("PoE 2 Price Checker").font(p.meta()).color(p.muted()));

    let head = row()
        .key("sidebar-head")
        .w_full()
        .pl(p.m.sidebar_px)
        .pr(6.0)
        .pt(PANEL_INSET + 8.0)
        .pb(12.0)
        .gap(6.0)
        .center_y()
        .child(brand)
        .child(collapse_toggle_btn(true, p));

    let mut nav = col().key("nav").role("list").w_full().px(8.0).gap(2.0);
    nav = nav.child(group_label("nav-group-settings", "SETTINGS", p));
    for tab in SETTINGS_TABS {
        nav = nav.child(expanded_nav_item(state, tab, p));
    }
    nav = nav.child(group_label("nav-group-account", "CONNECTION", p));
    nav = nav.child(expanded_nav_item(state, SettingsTab::Account, p));

    let foot = el()
        .key("sidebar-version")
        .px(p.m.sidebar_px)
        .pb(PANEL_INSET + 6.0)
        .child(
            text(format!("v{}", env!("CARGO_PKG_VERSION")))
                .font(p.meta())
                .color(p.faint()),
        );

    col()
        .key("sidebar-expanded")
        .w(EXPANDED_W)
        .h_full()
        .child(head)
        .child(nav)
        .child(spacer())
        .child(foot)
}

fn collapsed_rail(state: &AppState, p: Paint) -> El {
    let mut rail = col()
        .key("sidebar-rail")
        .w(COLLAPSED_W)
        .h_full()
        .pt(PANEL_INSET + 8.0)
        .pb(PANEL_INSET + 6.0)
        .items_center()
        .gap(4.0)
        .child(el().pb(8.0).center().child(collapse_toggle_btn(false, p)));

    for tab in SETTINGS_TABS {
        rail = rail.child(rail_nav_item(state, tab, p));
    }

    rail = rail.child(
        el().key("rail-sep")
            .w(24.0)
            .h(p.hair.max(0.5))
            .my(6.0)
            .fill(p.k.c.border_muted)
            .a11y_hidden(),
    );
    rail = rail.child(rail_nav_item(state, SettingsTab::Account, p));
    rail.child(spacer())
}

fn collapse_toggle_btn(open: bool, p: Paint) -> El {
    let (glyph, tip) = if open {
        (&icons::SIDEBAR_COLLAPSE, "Collapse sidebar to icons")
    } else {
        (&icons::SIDEBAR_EXPAND, "Expand sidebar")
    };
    el().key("sidebar-toggle")
        .role("button")
        .label(tip)
        .help(tip)
        .size(TOGGLE_SIZE, TOGGLE_SIZE)
        .center()
        .radius(p.m.radii.md)
        .continuous_corners()
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .focusable(true)
        .focus_ring(2.0, 0.0, p.k.c.border_focus)
        .on_press(|s: &mut AppState| s.sidebar.toggle())
        .child(icon(glyph, 16.0).color(p.k.c.icon_muted).a11y_hidden())
}

fn group_label(key: &'static str, label: &'static str, p: Paint) -> El {
    text(label)
        .key(key)
        .role("heading")
        .level(3)
        .font(p.tag())
        .color(p.faint())
        .px(10.0)
        .pt(10.0)
        .pb(3.0)
}

fn expanded_nav_item(state: &AppState, tab: SettingsTab, p: Paint) -> El {
    let selected = state.active_tab == tab;
    let icon_color = if selected {
        p.k.c.icon_base
    } else {
        p.k.c.icon_muted
    };
    let mut item = row()
        .key(nav_key(tab))
        .role("button")
        .label(tab.title())
        .help(tab.title())
        .w_full()
        .h(NAV_ITEM_H)
        .px(10.0)
        .gap(9.0)
        .center_y()
        .radius(p.m.radii.md)
        .continuous_corners()
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .transition(Transition::none())
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .motion(Spring::NONE)
        .focusable(true)
        .keyboard_focus_only()
        .focus_selected(selected)
        .focus_ring(2.0, -2.0, p.k.c.border_focus)
        .on_press(move |s: &mut AppState| s.set_active_tab(tab))
        .child(icon(tab.icon(), 16.0).color(icon_color).a11y_hidden())
        .child(
            text(tab.title())
                .font(if selected { p.strong() } else { p.row_title() })
                .color(if selected { p.text() } else { p.muted() })
                .grow(1.0)
                .truncate()
                .a11y_hidden(),
        );
    if selected {
        item = item.fill(p.k.c.layer_02).current(Current::Page);
    }
    item
}

fn rail_nav_item(state: &AppState, tab: SettingsTab, p: Paint) -> El {
    let selected = state.active_tab == tab;
    let icon_color = if selected {
        p.k.c.icon_base
    } else {
        p.k.c.icon_muted
    };
    let mut item = el()
        .key(nav_key(tab))
        .role("button")
        .label(tab.title())
        .help(tab.title())
        .size(RAIL_ICON_BTN, RAIL_ICON_BTN)
        .center()
        .radius(p.m.radii.md)
        .continuous_corners()
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .transition(Transition::none())
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .motion(Spring::NONE)
        .focusable(true)
        .keyboard_focus_only()
        .focus_selected(selected)
        .focus_ring(2.0, -2.0, p.k.c.border_focus)
        .on_press(move |s: &mut AppState| s.set_active_tab(tab))
        .child(icon(tab.icon(), 17.0).color(icon_color).a11y_hidden());
    if selected {
        item = item.fill(p.k.c.layer_02).current(Current::Page);
    }
    item
}

fn compact_tab_pill(state: &AppState, tab: SettingsTab, p: Paint) -> El {
    let selected = state.active_tab == tab;
    let icon_color = if selected {
        p.k.c.icon_base
    } else {
        p.k.c.icon_muted
    };
    let mut pill = row()
        .key(nav_key(tab))
        .role("button")
        .label(tab.title())
        .help(tab.title())
        .h(30.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(p.m.radii.md)
        .continuous_corners()
        .hover(p.k.c.hover)
        .press(p.k.c.pressed)
        .hover_motion(Anim::INSTANT, Anim::INSTANT)
        .on_press(move |s: &mut AppState| s.set_active_tab(tab))
        .child(icon(tab.icon(), 14.0).color(icon_color).a11y_hidden())
        .child(
            text(tab.title())
                .font(if selected {
                    p.strong()
                } else {
                    p.description()
                })
                .color(if selected { p.text() } else { p.muted() })
                .a11y_hidden(),
        );
    if selected {
        pill = pill.fill(p.k.c.layer_02).current(Current::Page);
    }
    pill
}

fn scroll_body(p: Paint, key: &str, content: El) -> El {
    let viewport = col()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .transition(Transition::none())
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .scroll_fade(
            ScrollFade::strength(20.0)
                .linear()
                .with_end(ScrollFade::strength(28.0).linear()),
        )
        .scroll_margin(20.0)
        .child(
            col()
                .key("inset")
                .w_full()
                .max_w(p.m.content_max + 2.0 * p.m.card_edge())
                .self_center()
                .px(p.m.card_edge())
                .pt(16.0)
                .pb(28.0)
                .child(content),
        );
    rune_kit::scroll_bar(p.k, &format!("{key}-area"), key, viewport)
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .transition(Transition::none())
}

const fn nav_key(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::General => "nav-general",
        SettingsTab::Shortcuts => "nav-shortcuts",
        SettingsTab::ChatCommands => "nav-chat",
        SettingsTab::RegexHotkeys => "nav-regex",
        SettingsTab::Account => "nav-account",
    }
}
