//! Monochrome 16×16 stroke SVG icons (`rune::Icon`) for Settings navigation and section headers.

use rune::Icon;

/// Sliders icon (`General` tab and `Price Check & Appearance` section).
pub static SLIDERS: Icon = Icon {
    name: "bp-sliders",
    view: 16.0,
    body: r#"<path d="M2 4h3M8 4h6M2 8h7M12 8h2M2 12h4M9 12h5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/><circle cx="6.5" cy="4" r="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="10.5" cy="8" r="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="7.5" cy="12" r="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/>"#,
};

/// Keyboard icon (`Shortcuts` tab and section).
pub static KEYBOARD: Icon = Icon {
    name: "bp-keyboard",
    view: 16.0,
    body: r#"<rect x="1.5" y="3.5" width="13" height="9" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M4 6.5h1M7.5 6.5h1M11 6.5h1M4.5 9.5h7" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

/// Speech bubble icon (`Chat Commands` tab, `Configured Commands`, and `Activity & Whispers`).
pub static MESSAGE: Icon = Icon {
    name: "bp-message",
    view: 16.0,
    body: r#"<path d="M2.5 3.5h11a1 1 0 0 1 1 1v6.2a1 1 0 0 1-1 1H6.8L3.4 14v-2.3h-.9a1 1 0 0 1-1-1V4.5a1 1 0 0 1 1-1Z" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/><path d="M4.8 6.8h6.4M4.8 9.2h4" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

/// Magnifying glass icon (`Regex Hotkeys` tab and section).
pub static SEARCH: Icon = Icon {
    name: "bp-search",
    view: 16.0,
    body: r#"<circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M10.4 10.4 13.8 13.8" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};

/// Shielded user icon (`PoE 2 Account` tab).
pub static USER_SHIELD: Icon = Icon {
    name: "bp-user-shield",
    view: 16.0,
    body: r#"<circle cx="7" cy="5.2" r="2.6" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M2.4 13.5c.4-2.6 2.3-4.1 4.6-4.1 1 0 1.9.3 2.7.8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><path d="M12.2 8.2 14.5 9v2.1c0 1.5-1 2.6-2.3 3.1-1.3-.5-2.3-1.6-2.3-3.1V9l2.3-.8Z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#,
};

/// Globe icon (`Trade League` section).
pub static GLOBE: Icon = Icon {
    name: "bp-globe",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.4"/><ellipse cx="8" cy="8" rx="2.7" ry="6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M2.2 8h11.6" stroke="currentColor" stroke-width="1.3"/>"#,
};

/// Download arrow icon (`Updates` section).
pub static DOWNLOAD: Icon = Icon {
    name: "bp-download",
    view: 16.0,
    body: r#"<path d="M8 2.5v7.5M5.2 7.4 8 10.2l2.8-2.8M2.5 11.5v1.3a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-1.3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Terminal prompt icon (`Common Commands` section).
pub static TERMINAL: Icon = Icon {
    name: "bp-terminal",
    view: 16.0,
    body: r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M4.2 6.2 6.4 8l-2.2 1.8M7.8 10.2h3.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Key icon (`Session & Cloudflare` section).
pub static KEY: Icon = Icon {
    name: "bp-key",
    view: 16.0,
    body: r#"<circle cx="5.5" cy="9.5" r="3" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M7.7 7.3 13.5 2M11 4.4l2 2M9.2 6.1l1.5 1.5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#,
};

/// Extension plug icon (`Chrome Extension Sync` section).
pub static PUZZLE: Icon = Icon {
    name: "bp-puzzle",
    view: 16.0,
    body: r#"<path d="M6 2.5v2.8M10 2.5v2.8M4 5.3h8v3.1a4 4 0 0 1-8 0V5.3ZM8 12.4v1.8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Book guide icon (`Setup Guide` row).
pub static BOOK: Icon = Icon {
    name: "bp-book",
    view: 16.0,
    body: r#"<rect x="2.5" y="2" width="11" height="12" rx="1.4" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M5.5 2.2v11.6M8 6h3M8 8.8h3" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

/// Power symbol icon (`Application` section and `Close completely` row).
pub static POWER: Icon = Icon {
    name: "bp-power",
    view: 16.0,
    body: r#"<path d="M8 2.2v5.4M4.8 4.1a5.2 5.2 0 1 0 6.4 0" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round"/>"#,
};

/// Sidebar collapse icon (panel-left with filled rail stripe).
pub static SIDEBAR_COLLAPSE: Icon = Icon {
    name: "bp-sidebar-collapse",
    view: 16.0,
    body: r#"<rect x="1.8" y="2.5" width="12.4" height="11" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.35"/><path d="M5.6 2.8v10.4" stroke="currentColor" stroke-width="1.35"/><rect x="2.5" y="3.2" width="3" height="9.6" rx="1" fill="currentColor" fill-opacity="0.35"/>"#,
};

/// Sidebar expand icon (panel-left outline with chevron).
pub static SIDEBAR_EXPAND: Icon = Icon {
    name: "bp-sidebar-expand",
    view: 16.0,
    body: r#"<rect x="1.8" y="2.5" width="12.4" height="11" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.35"/><path d="M5.6 2.8v10.4M8.7 6.3l1.7 1.7-1.7 1.7" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

/// Cogwheel icon (`Settings` trigger in Economy Search).
pub static SETTINGS: Icon = Icon {
    name: "bp-settings",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="8" cy="8" r="4.6" fill="none" stroke="currentColor" stroke-width="1.35"/><path d="M8 1.5v1.9M8 12.6v1.9M1.5 8h1.9M12.6 8h1.9M3.4 3.4l1.35 1.35M11.25 11.25l1.35 1.35M12.6 3.4l-1.35 1.35M4.75 11.25l-1.35 1.35" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#,
};
