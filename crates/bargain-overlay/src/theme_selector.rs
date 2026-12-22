//! OpenCode-style searchable theme selector modal with live keyboard preview (`↑`/`↓`).

use anomaly_rune_ui::{Paint, SurfaceLevel, surface};
use bargain_platform::normalize_theme;
use rune::{El, Key, KeyEvent, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{ScrollBarStyle, TextInput};

use crate::state::AppState;
use crate::themes::{theme_display_name, theme_swatch_colors};
use crate::themes_data::{OPENCODE_THEMES, ThemeEntry};

const MODAL_WIDTH: f32 = 440.0;
const MODAL_RADIUS: f32 = 14.0;
const ROW_HEIGHT: f32 = 34.0;
const LIST_MAX_HEIGHT: f32 = 340.0;
const TRIGGER_KEY: &str = "theme-selector-trigger";

/// Interactive state for the searchable Theme Selector modal.
#[derive(Clone, Debug, Default)]
pub struct ThemeSelectorState {
    pub open: bool,
    pub query: TextEdit,
    pub highlighted: usize,
    pub original_theme: String,
}

impl ThemeSelectorState {
    /// Opens the selector modal positioned on `current_theme`.
    pub fn open(&mut self, current_theme: &str) {
        self.open = true;
        self.query = TextEdit::new("");
        current_theme.clone_into(&mut self.original_theme);
        let norm = normalize_theme(current_theme);
        self.highlighted = OPENCODE_THEMES
            .iter()
            .position(|entry| entry.id == norm)
            .unwrap_or(0);
    }

    /// Returns themes matching `self.query`, ranking prefix matches ahead of substring matches.
    #[must_use]
    pub fn filtered_themes(&self) -> Vec<&'static ThemeEntry> {
        let needle = self.query.text.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return OPENCODE_THEMES.iter().collect();
        }
        let mut ranked: Vec<(u8, usize, &'static ThemeEntry)> = OPENCODE_THEMES
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                let name_lower = entry.name.to_ascii_lowercase();
                let id_lower = entry.id.to_ascii_lowercase();
                let rank = if name_lower.starts_with(&needle) || id_lower.starts_with(&needle) {
                    0
                } else if name_lower.contains(&needle) || id_lower.contains(&needle) {
                    1
                } else {
                    return None;
                };
                Some((rank, idx, entry))
            })
            .collect();
        ranked.sort_by_key(|(rank, idx, _)| (*rank, *idx));
        ranked.into_iter().map(|(_, _, entry)| entry).collect()
    }
}

fn theme_row_key(id: &str) -> String {
    format!("theme-row-{id}")
}

impl AppState {
    /// Opens the OpenCode-style searchable theme selector modal.
    pub fn open_theme_selector(&mut self, tx: &mut Tx) {
        self.theme_selector.open(&self.theme);
        tx.instant();
        tx.scroll_into_view(theme_row_key(&self.theme));
    }

    /// Applies `theme_id` transiently in Settings for live preview without persisting to disk.
    pub fn preview_theme(&mut self, theme_id: &str) {
        self.theme = normalize_theme(theme_id);
    }

    /// Reverts the live preview to the previously saved theme and closes the selector.
    pub fn cancel_theme_selector(&mut self, tx: &mut Tx) {
        self.theme.clone_from(&self.theme_selector.original_theme);
        self.theme_selector.open = false;
        tx.instant();
        tx.focus(TRIGGER_KEY, true);
    }

    /// Persists `theme_id`, updates the live overlay popup, and closes the selector modal.
    pub fn commit_theme_selector(&mut self, theme_id: &str, tx: &mut Tx) {
        self.theme_selector.open = false;
        self.select_theme(theme_id);
        tx.instant();
        tx.focus(TRIGGER_KEY, true);
    }

    /// Moves the modal highlight by `delta` with wrap-around and previews the theme immediately.
    pub fn step_theme_selector(&mut self, delta: isize, tx: &mut Tx) {
        let filtered = self.theme_selector.filtered_themes();
        if filtered.is_empty() {
            return;
        }
        let len = filtered.len();
        let cur = self.theme_selector.highlighted.min(len - 1);
        let next = step_wrapped_index(cur, delta, len);
        self.theme_selector.highlighted = next;
        let entry = filtered[next];
        self.preview_theme(entry.id);
        tx.instant();
        tx.color_motion(Spring::NONE);
        tx.scroll_into_view(theme_row_key(entry.id));
    }

    /// Steps directly through themes from the unfocused/focused trigger field and persists the choice.
    pub fn step_theme_inline(&mut self, delta: isize) {
        let len = OPENCODE_THEMES.len();
        if len == 0 {
            return;
        }
        let norm = normalize_theme(&self.theme);
        let cur = OPENCODE_THEMES
            .iter()
            .position(|entry| entry.id == norm)
            .unwrap_or(0);
        let next = step_wrapped_index(cur, delta, len);
        self.select_theme(OPENCODE_THEMES[next].id);
    }

    /// Resets highlight to the top match and previews it live whenever the filter query changes.
    pub fn on_theme_query_changed(&mut self) {
        self.theme_selector.highlighted = 0;
        let filtered = self.theme_selector.filtered_themes();
        if let Some(first) = filtered.first() {
            self.preview_theme(first.id);
        }
    }
}

fn step_wrapped_index(current: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let len_i = isize::try_from(len).unwrap_or(isize::MAX);
    let cur_i = isize::try_from(current % len).unwrap_or(0);
    let shifted = (cur_i + delta).rem_euclid(len_i);
    usize::try_from(shifted).unwrap_or(0)
}

fn swatch_dots(id: &str, dark: bool) -> El {
    let colors = theme_swatch_colors(id, dark);
    row()
        .gap(3.0)
        .center_y()
        .child(
            el().size(8.0, 8.0)
                .radius(4.0)
                .fill(colors[0])
                .border(0.75, colors[2]),
        )
        .child(el().size(8.0, 8.0).radius(4.0).fill(colors[1]))
        .child(el().size(8.0, 8.0).radius(4.0).fill(colors[2]))
}

/// Renders the compact Settings trigger button that opens the searchable theme modal.
/// Supports `↑`/`↓` directly on the focused trigger for quick inline cycling.
#[must_use]
pub fn theme_selector_trigger(state: &AppState, p: Paint) -> El {
    let inner = row()
        .w_full()
        .px(9.0)
        .py(5.0)
        .gap(7.0)
        .center_y()
        .child(swatch_dots(&state.theme, state.dark))
        .child(
            text(theme_display_name(&state.theme))
                .font(p.description())
                .color(p.text()),
        )
        .child(spacer())
        .child(icon(p.k.glyph.search, 13.0).color(p.faint()).a11y_hidden());

    surface::control_field(el().w(220.0).child(inner), p, p.m.radii.md, false)
        .key(TRIGGER_KEY)
        .role("button")
        .label("Color theme (Enter to filter, Up/Down to cycle)")
        .help("Click or press Enter to filter themes; ↑/↓ to cycle inline")
        .focusable(true)
        .hit()
        .on_press(AppState::open_theme_selector)
        .on_key(
            |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                Key::Enter => {
                    s.open_theme_selector(tx);
                    true
                }
                Key::Up => {
                    s.step_theme_inline(-1);
                    tx.instant();
                    true
                }
                Key::Down => {
                    s.step_theme_inline(1);
                    tx.instant();
                    true
                }
                _ => false,
            },
        )
}

/// Mounts the OpenCode-style searchable Theme Selector dialog onto `layer` when open.
pub fn mount_theme_selector_modal(state: &AppState, p: Paint, layer: &mut Vec<El>) {
    if !state.theme_selector.open {
        return;
    }
    let filtered = state.theme_selector.filtered_themes();
    let highlighted = state
        .theme_selector
        .highlighted
        .min(filtered.len().saturating_sub(1));

    let scrim = p.k.c.scrim;
    layer.push(
        el().key("theme-selector-scrim")
            .role("none")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(scrim.alpha(scrim.a * if p.dark() { 0.7 } else { 0.35 }))
            .a11y_hidden(),
    );

    let head = selector_head(state, p);
    let list_scroll = selector_list(state, &filtered, highlighted, p);
    let foot = selector_footer(filtered.len(), p);

    let dialog = col()
        .key("theme-selector-dialog")
        .role("dialog")
        .label("Select color theme")
        .w_full()
        .max_w(MODAL_WIDTH)
        .shrink()
        .min_h(0.0)
        .clip_rounded(MODAL_RADIUS)
        .preserve_focus_on_press(true)
        .child(head)
        .child(hairline_rule("theme-rule-top", p))
        .child(list_scroll)
        .child(hairline_rule("theme-rule-foot", p))
        .child(foot);

    let modal_frame = surface::apply(dialog, p, SurfaceLevel::Overlay, MODAL_RADIUS)
        .modal_tx(true, AppState::cancel_theme_selector);
    layer.push(
        col()
            .key("theme-selector-layer")
            .role("none")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .pt(84.0)
            .pb(24.0)
            .px(24.0)
            .items_center()
            .child(modal_frame),
    );
}

fn selector_head(state: &AppState, p: Paint) -> El {
    let input = TextInput::new(&state.theme_selector.query)
        .plain()
        .autofocus()
        .placeholder("Filter themes…")
        .width(None)
        .on_edit(|s: &mut AppState| &mut s.theme_selector.query)
        .on_change(|s: &mut AppState, _| s.on_theme_query_changed())
        .on_key_preview(
            |s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                Key::Down | Key::Command('n') => {
                    s.step_theme_selector(1, tx);
                    true
                }
                Key::Up | Key::Command('p') => {
                    s.step_theme_selector(-1, tx);
                    true
                }
                Key::PageDown => {
                    s.step_theme_selector(8, tx);
                    true
                }
                Key::PageUp => {
                    s.step_theme_selector(-8, tx);
                    true
                }
                Key::Enter => {
                    let filtered = s.theme_selector.filtered_themes();
                    if let Some(entry) = filtered.get(
                        s.theme_selector
                            .highlighted
                            .min(filtered.len().saturating_sub(1)),
                    ) {
                        s.commit_theme_selector(entry.id, tx);
                    }
                    true
                }
                Key::Escape => {
                    s.cancel_theme_selector(tx);
                    true
                }
                _ => false,
            },
        )
        .build(p.k)
        .key("theme-selector-input")
        .label("Filter color themes")
        .grow(1.0)
        .shrink()
        .min_w(0.0);

    row()
        .key("theme-selector-head")
        .w_full()
        .h(48.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .child(
            icon(p.k.glyph.search, 15.0)
                .color(p.k.c.icon_muted)
                .a11y_hidden(),
        )
        .child(input)
        .child(surface::mini_caps(p, "theme-esc", &["Esc"], 18.0))
}

fn selector_list(
    state: &AppState,
    filtered: &[&'static ThemeEntry],
    highlighted: usize,
    p: Paint,
) -> El {
    let mut rows = col()
        .key("theme-selector-rows")
        .role("listbox")
        .label("Available color themes")
        .w_full()
        .padding(6.0)
        .gap(2.0);
    if filtered.is_empty() {
        rows = rows.child(
            el().w_full().py(22.0).center().child(
                text("No matching themes")
                    .font(p.description())
                    .color(p.faint()),
            ),
        );
    } else {
        let saved = normalize_theme(&state.theme_selector.original_theme);
        for (idx, entry) in filtered.iter().enumerate() {
            rows = rows.child(theme_row(
                entry,
                state.dark,
                idx == highlighted,
                entry.id == saved,
                p,
            ));
        }
    }

    #[allow(
        clippy::cast_precision_loss,
        reason = "theme list has <= 100 rows so height fits exactly in f32"
    )]
    let list_h =
        (filtered.len().max(1) as f32 * (ROW_HEIGHT + 2.0) + 12.0).clamp(56.0, LIST_MAX_HEIGHT);
    let scroll_style = ScrollBarStyle::from_kit(p.k).always_visible();
    el().w_full().h(list_h).child(
        scroll_style.fill_viewport(
            col()
                .key("theme-selector-scroll")
                .w_full()
                .h_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows.pr(8.0)),
        ),
    )
}

fn theme_row(entry: &'static ThemeEntry, dark: bool, active: bool, saved: bool, p: Paint) -> El {
    let mut line = row()
        .key(theme_row_key(entry.id))
        .role("option")
        .w_full()
        .h(ROW_HEIGHT)
        .px(10.0)
        .gap(9.0)
        .radius(8.0)
        .center_y()
        .hit()
        .child(swatch_dots(entry.id, dark))
        .child(
            text(entry.name)
                .font(if active { p.strong() } else { p.description() })
                .color(if active { p.text() } else { p.muted() }),
        );
    if !entry.name.eq_ignore_ascii_case(entry.id) {
        line = line.child(text(entry.id).font(p.meta()).color(p.faint()));
    }
    line = line.child(spacer());
    if saved {
        line = line.child(text("Saved").font(p.meta()).color(p.faint()));
    }
    if active {
        line = line.fill(p.k.c.layer_02);
    }
    let id = entry.id;
    line.on_press(move |s: &mut AppState, tx: &mut Tx| s.commit_theme_selector(id, tx))
}

fn selector_footer(count: usize, p: Paint) -> El {
    row()
        .key("theme-selector-foot")
        .w_full()
        .h(34.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .child(
            text(format!("{count} themes"))
                .font(p.tabular(p.meta()))
                .color(p.faint()),
        )
        .child(spacer())
        .child(
            text("↑↓ Preview · ↵ Apply · Esc Cancel")
                .font(p.meta())
                .color(p.faint()),
        )
}

fn hairline_rule(key: &str, p: Paint) -> El {
    el().key(key.to_owned())
        .w_full()
        .h(p.hair.max(0.5))
        .fill(p.k.c.border_muted)
}
