//! Live `OpenCode` color theme application on top of `anomaly-rune-ui::Kit`.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use anomaly_rune_ui::color::{mix_srgb, srgb};
use anomaly_rune_ui::{DensityProfile, Paint, SurfaceLevel, caption, kit, surface};
use bargain_platform::normalize_theme;
use rune::{Color, El, col, el, row};
use rune_kit::{CheckboxColors, Kit, StateColors};

use crate::state::AppState;
use crate::themes_data::{OPENCODE_THEMES, ThemePalette};

/// Default `OpenCode` theme identifier (uses `anomaly-rune-ui`'s native default kit untouched).
pub const DEFAULT_THEME_ID: &str = "oc-2";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    id: &'static str,
    dark: bool,
    profile: DensityProfile,
    srgb: bool,
}

/// Returns 3 preview swatch colors (`[bg_base, text_accent, bg_accent]`) for a theme and polarity.
#[must_use]
pub fn theme_swatch_colors(id: &str, dark: bool) -> [Color; 3] {
    let norm = normalize_theme(id);
    if let Some(entry) = OPENCODE_THEMES.iter().find(|item| item.id == norm)
        && let Some((dark_pal, light_pal)) = entry.palettes
    {
        let pal = if dark { dark_pal } else { light_pal };
        return [
            srgb(pal.bg_base),
            srgb(pal.text_accent),
            srgb(pal.bg_accent),
        ];
    }
    let k = kit(dark, DensityProfile::Utility);
    [k.c.bg_base, k.c.text_accent, k.c.bg_accent]
}

/// Returns the display name for `id`, falling back to `"OpenCode"`.
#[must_use]
pub fn theme_display_name(id: &str) -> &'static str {
    let norm = id.trim().to_ascii_lowercase();
    OPENCODE_THEMES
        .iter()
        .find(|entry| entry.id == norm)
        .map_or("OpenCode", |entry| entry.name)
}

/// Builds a [`Paint`] configured with the requested `OpenCode` theme and polarity.
#[must_use]
pub fn theme_paint<S>(
    cx: &rune::Cx<S>,
    theme_id: &str,
    dark: bool,
    profile: DensityProfile,
) -> Paint {
    let mut p = Paint::from_cx(cx, Some(dark), profile);
    let norm = normalize_theme(theme_id);
    if norm == DEFAULT_THEME_ID {
        return p;
    }
    let Some(entry) = OPENCODE_THEMES.iter().find(|item| item.id == norm) else {
        return p;
    };
    let Some((dark_pal, light_pal)) = entry.palettes else {
        return p;
    };
    let pal = if dark { dark_pal } else { light_pal };
    p.k = cached_kit(entry.id, dark, profile, pal);
    p
}

fn cached_kit(
    id: &'static str,
    dark: bool,
    profile: DensityProfile,
    pal: ThemePalette,
) -> &'static Kit {
    static CACHE: OnceLock<Mutex<HashMap<CacheKey, &'static Kit>>> = OnceLock::new();
    let key = CacheKey {
        id,
        dark,
        profile,
        srgb: rune::theme::blends_srgb(),
    };
    let mutex = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&existing) = guard.get(&key) {
        return existing;
    }
    let built = apply_palette(kit(dark, profile).clone(), dark, pal);
    let leaked: &'static Kit = Box::leak(Box::new(built));
    guard.insert(key, leaked);
    leaked
}

fn apply_palette(mut k: Kit, dark: bool, pal: ThemePalette) -> Kit {
    let base = srgb(pal.bg_base);
    let deep = srgb(pal.bg_deep);
    let l1 = srgb(pal.layer_01);
    let l2 = srgb(pal.layer_02);
    let l3 = srgb(pal.layer_03);
    let l4 = srgb(pal.layer_04);
    let bg_accent = srgb(pal.bg_accent);
    let txt = srgb(pal.text_base);
    let muted = srgb(pal.text_muted);
    let faint = srgb(pal.text_faint);
    let accent = srgb(pal.text_accent);
    let inv_bg = srgb(pal.bg_inverse);
    let inv_txt = srgb(pal.text_inverse);
    let wash_target = if dark {
        srgb(0xFF_FFFF)
    } else {
        srgb(0x00_0000)
    };

    let c = &mut k.c;
    c.page = deep;
    c.bg_base = base;
    c.bg_deep = deep;
    c.layer_01 = l1;
    c.layer_02 = l2;
    c.layer_03 = l3;
    c.layer_04 = l4;
    c.bg_accent = bg_accent;
    c.bg_inverse = inv_bg;
    c.bg_contrast = l4;
    c.bg_button_neutral = l2;
    c.submit_fg = inv_txt;
    c.submit_icon = inv_txt;

    c.text_base = txt;
    c.text_muted = muted;
    c.text_faint = faint;
    c.text_accent = accent;
    c.text_inverse = inv_txt;
    c.text_contrast = inv_bg;

    c.icon_base = txt;
    c.icon_muted = muted;
    c.icon_faint = faint;
    c.icon_accent = accent;
    c.icon_inverse = inv_txt;
    c.icon_contrast = inv_bg;

    c.border_muted = mix_srgb(base, wash_target, if dark { 0.08 } else { 0.09 });
    c.border_base = mix_srgb(base, wash_target, if dark { 0.12 } else { 0.14 });
    c.border_strong = mix_srgb(base, wash_target, if dark { 0.22 } else { 0.24 });
    c.border_focus = accent;

    c.hover = mix_srgb(base, wash_target, if dark { 0.07 } else { 0.06 });
    c.pressed = mix_srgb(base, wash_target, if dark { 0.12 } else { 0.10 });

    c.surface_base = deep;
    c.surface_weak = l1;
    c.surface_hover = l2;
    c.surface_raised = l1;
    c.surface_raised_base = l1;
    c.surface_raised_hover = l2;
    c.surface_float = l2;
    c.surface_disabled = l1;
    c.border_weak = c.border_muted;
    c.border_hover = c.border_strong;
    c.border_active = accent;
    c.border_disabled = c.border_muted;
    c.text_strong = txt;
    c.text_weak = muted;
    c.text_invert_strong = inv_txt;
    c.icon_weaker = faint;
    c.std_border = c.border_base;
    c.std_icon = txt;
    c.std_icon_invert = inv_txt;
    c.std_icon_strong = txt;
    c.std_text = txt;

    c.info = derive_state(base, srgb(pal.info), dark);
    c.success = derive_state(base, srgb(pal.success), dark);
    c.warning = derive_state(base, srgb(pal.warning), dark);
    c.danger = derive_state(base, srgb(pal.danger), dark);

    let knob_on = c.knob_on;
    k.metrics.checkbox = Some(CheckboxColors {
        fill: bg_accent,
        border: bg_accent,
        mark: knob_on,
        ..CheckboxColors::kit(&k)
    });
    k
}

/// Applies a themed card/overlay surface using the active theme's `layer_01` / `bg_base`
/// instead of `anomaly-rune-ui`'s hardcoded neutral charcoal fill.
#[must_use]
pub fn themed_surface(element: El, p: Paint, level: SurfaceLevel, radius: f32) -> El {
    let fill = match level {
        SurfaceLevel::Card => p.k.c.layer_01,
        SurfaceLevel::Panel | SurfaceLevel::Floating | SurfaceLevel::Overlay => p.k.c.bg_base,
    };
    let (top, bottom) = level.rim_over(p, fill);
    element
        .radius(radius)
        .continuous_corners()
        .fill(fill)
        .border_gradient(surface::RIM, top, bottom)
}

/// Drop-in replacement for `anomaly_rune_ui::SettingsSection` whose card fill follows the
/// active theme's `layer_01` instead of hardcoded neutral `#1b1b1d` / `#f7f7f8`.
pub struct ThemedSection {
    key: String,
    title: String,
    icon: Option<&'static rune::Icon>,
    caption: Option<String>,
    accessory: Option<El>,
    rows: Vec<El>,
    below: Vec<El>,
}

impl ThemedSection {
    /// Starts a themed settings section.
    #[must_use]
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            icon: None,
            caption: None,
            accessory: None,
            rows: Vec::new(),
            below: Vec::new(),
        }
    }

    /// Optional 14pt monochrome icon rendered before the section label.
    #[must_use]
    pub const fn icon(mut self, glyph: &'static rune::Icon) -> Self {
        self.icon = Some(glyph);
        self
    }

    /// Optional control aligned to the right of the section label.
    #[must_use]
    pub fn accessory(mut self, accessory: El) -> Self {
        self.accessory = Some(accessory);
        self
    }

    /// Optional muted caption aligned to the right of the section label.
    #[must_use]
    pub fn caption(mut self, copy: impl Into<String>) -> Self {
        self.caption = Some(copy.into());
        self
    }

    /// Appends one row inside the themed card.
    #[must_use]
    pub fn row(mut self, item: El) -> Self {
        self.rows.push(item);
        self
    }

    /// Appends free content below the card.
    #[must_use]
    pub fn below(mut self, content: El) -> Self {
        self.below.push(content);
        self
    }

    /// Builds the section element using `themed_surface` for the card background.
    #[must_use]
    pub fn build(self, p: Paint) -> El {
        let accessory = self
            .accessory
            .or_else(|| self.caption.map(|copy| caption(p, copy)));
        let mut header = row()
            .key("header")
            .min_h(anomaly_rune_ui::theme::SECTION_LABEL_LINE)
            .mx(p.m.row_px)
            .gap(6.0)
            .center_y();
        if let Some(glyph) = self.icon {
            header = header.child(
                rune::icon(glyph, 14.0)
                    .color(p.k.c.icon_muted)
                    .a11y_hidden(),
            );
        }
        let header = header
            .child(p.section_label(&self.title).grow(1.0))
            .children(accessory);

        let mut root = col().key(self.key).gap(p.m.label_gap).child(header);
        if !self.rows.is_empty() {
            let radius = p.m.radii.lg;
            let last = self.rows.len().saturating_sub(1);
            let mut card = col().key("card").w_full();
            for (index, item) in self.rows.into_iter().enumerate() {
                if index > 0 {
                    card = card.child(
                        el().key(format!("sep{index}"))
                            .w_full()
                            .px(p.m.row_px)
                            .child(el().w_full().h(p.hair.max(0.5)).fill(p.k.c.border_muted)),
                    );
                }
                let top = if index == 0 { radius } else { 0.0 };
                let bottom = if index == last { radius } else { 0.0 };
                card = card.child(
                    item.corners([top, top, bottom, bottom])
                        .continuous_corners(),
                );
            }
            root = root.child(themed_surface(card, p, SurfaceLevel::Card, radius));
        }
        root.children(self.below)
    }
}

fn derive_state(card: Color, signal: Color, dark: bool) -> StateColors {
    let wash = if dark { 0.12 } else { 0.10 };
    let rim = if dark { 0.28 } else { 0.24 };
    StateColors {
        bg: mix_srgb(card, signal, wash),
        border: mix_srgb(card, signal, rim),
        fg: signal,
        icon: signal,
    }
}

impl AppState {
    /// Selects a color theme, persists it, and updates the live overlay popup.
    pub fn select_theme(&mut self, theme_id: &str) {
        let normalized = normalize_theme(theme_id);
        self.theme.clone_from(&normalized);
        self.dispatch_preferences(crate::filter_state::PreferencePatch {
            theme: Some(normalized),
            ..crate::filter_state::PreferencePatch::default()
        });
    }

    /// Toggles dark/light appearance, persists it, and updates the live overlay popup.
    pub fn apply_dark_mode(&mut self, dark: bool) {
        self.dark = dark;
        self.dispatch_preferences(crate::filter_state::PreferencePatch {
            dark_mode: Some(dark),
            ..crate::filter_state::PreferencePatch::default()
        });
    }
}
