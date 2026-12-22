//! Cross-platform synthetic keyboard chord types and sequence builders.

/// Physical modifier keys that must be released before injecting `Ctrl+C` / `Ctrl+V`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModifierKey {
    LeftCtrl,
    RightCtrl,
    LeftShift,
    RightShift,
    LeftAlt,
    RightAlt,
    LeftMeta,
    RightMeta,
}

/// Keys emitted in a synthetic copy/paste/chat sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputKey {
    Modifier(ModifierKey),
    C,
    V,
    Enter,
}

/// Single key press or release step in a synthetic sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyAction {
    pub key: InputKey,
    pub pressed: bool,
}

/// Configurable press/release timings (in milliseconds) for synthetic key injection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CopyTiming {
    pub pre_release_ms: u64,
    pub modifier_settle_ms: u64,
    pub key_hold_ms: u64,
    pub post_key_ms: u64,
    pub post_release_ms: u64,
}

impl Default for CopyTiming {
    fn default() -> Self {
        Self {
            pre_release_ms: 15,
            modifier_settle_ms: 12,
            key_hold_ms: 20,
            post_key_ms: 6,
            post_release_ms: 15,
        }
    }
}

/// Picks a `Control` keycode that avoids colliding with the user's held `Ctrl`.
///
/// Prefers `RightCtrl` (distinct from `LeftCtrl` so a racing physical/remote
/// `LeftCtrl` release cannot cancel the synthetic copy chord into a bare `C`).
/// Always leaves `Alt` on `LeftAlt` because `RightAlt` is `AltGr` on EU layouts.
#[must_use]
pub fn choose_copy_ctrl_key(held_modifiers: &[ModifierKey]) -> ModifierKey {
    if held_modifiers.contains(&ModifierKey::RightCtrl)
        && !held_modifiers.contains(&ModifierKey::LeftCtrl)
    {
        ModifierKey::LeftCtrl
    } else {
        ModifierKey::RightCtrl
    }
}

/// Builds a modifier-clean copy sequence that releases any held modifiers,
/// sends `Ctrl+C` using a non-colliding `Ctrl` key, and optionally restores modifiers.
#[must_use]
pub fn build_copy_sequence(
    held_modifiers: &[ModifierKey],
    restore_modifiers: bool,
) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let mut actions = Vec::with_capacity(held_modifiers.len() * 2 + 4);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if restore_modifiers {
        for &modifier in held_modifiers {
            actions.push(KeyAction {
                key: InputKey::Modifier(modifier),
                pressed: true,
            });
        }
    }
    actions
}

/// Builds a modifier-clean `Ctrl+Alt+C` sequence so PoE 2 copies advanced mod roll ranges.
#[must_use]
pub fn build_advanced_copy_sequence(
    held_modifiers: &[ModifierKey],
    restore_modifiers: bool,
) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let mut actions = Vec::with_capacity(held_modifiers.len() * 2 + 6);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ModifierKey::LeftAlt),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::C,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ModifierKey::LeftAlt),
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if restore_modifiers {
        for &modifier in held_modifiers {
            actions.push(KeyAction {
                key: InputKey::Modifier(modifier),
                pressed: true,
            });
        }
    }
    actions
}

/// Builds a modifier-clean `Ctrl+V` sequence for pasting regex or chat text.
#[must_use]
pub fn build_paste_sequence(
    held_modifiers: &[ModifierKey],
    restore_modifiers: bool,
) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let mut actions = Vec::with_capacity(held_modifiers.len() * 2 + 4);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if restore_modifiers {
        for &modifier in held_modifiers {
            actions.push(KeyAction {
                key: InputKey::Modifier(modifier),
                pressed: true,
            });
        }
    }
    actions
}

/// Builds a modifier-clean chat macro sequence: `Enter`, `Ctrl+V`, and optionally `Enter`.
#[must_use]
pub fn build_chat_sequence(held_modifiers: &[ModifierKey], submit: bool) -> Vec<KeyAction> {
    let ctrl = choose_copy_ctrl_key(held_modifiers);
    let extra = if submit { 2 } else { 0 };
    let mut actions = Vec::with_capacity(held_modifiers.len() + 6 + extra);
    for &modifier in held_modifiers {
        actions.push(KeyAction {
            key: InputKey::Modifier(modifier),
            pressed: false,
        });
    }
    actions.push(KeyAction {
        key: InputKey::Enter,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::Enter,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: true,
    });
    actions.push(KeyAction {
        key: InputKey::V,
        pressed: false,
    });
    actions.push(KeyAction {
        key: InputKey::Modifier(ctrl),
        pressed: false,
    });
    if submit {
        actions.push(KeyAction {
            key: InputKey::Enter,
            pressed: true,
        });
        actions.push(KeyAction {
            key: InputKey::Enter,
            pressed: false,
        });
    }
    actions
}
