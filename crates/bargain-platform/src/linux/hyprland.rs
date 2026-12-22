//! Hyprland Unix domain socket IPC client and monitor-local placement math.

use std::env;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::error::PlatformError;
use crate::settings::AppSettings;

const IPC_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_RESPONSE_BYTES: u64 = 256 * 1024;
const POE2_STEAM_APP_ID: &str = "2694490";

/// Global logical cursor position reported by Hyprland.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct CursorPos {
    pub x: f32,
    pub y: f32,
}

/// Active window metadata returned by `j/activewindow`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ActiveWindow {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub pid: i64,
    #[serde(default)]
    pub monitor: i64,
    #[serde(default)]
    pub xwayland: bool,
    #[serde(default)]
    pub fullscreen: i64,
}

/// Monitor layout metadata returned by `j/monitors`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonitorInfo {
    pub id: i64,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    #[serde(default)]
    pub focused: bool,
}

pub use crate::traits::OverlayRect;

/// Direct request client for Hyprland's `.socket.sock`.
#[derive(Clone, Debug)]
pub struct HyprlandClient {
    socket_path: PathBuf,
}

impl HyprlandClient {
    /// Builds a client from `XDG_RUNTIME_DIR` and `HYPRLAND_INSTANCE_SIGNATURE`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] when required environment
    /// variables or the socket path are missing.
    pub fn from_env() -> Result<Self, PlatformError> {
        let runtime_dir = env::var_os("XDG_RUNTIME_DIR")
            .ok_or_else(|| PlatformError::HyprlandUnavailable("XDG_RUNTIME_DIR is unset".into()))?;
        let signature = env::var_os("HYPRLAND_INSTANCE_SIGNATURE").ok_or_else(|| {
            PlatformError::HyprlandUnavailable("HYPRLAND_INSTANCE_SIGNATURE is unset".into())
        })?;
        let socket_path = PathBuf::from(runtime_dir)
            .join("hypr")
            .join(signature)
            .join(".socket.sock");
        if !socket_path.exists() {
            return Err(PlatformError::HyprlandUnavailable(format!(
                "socket not found at {}",
                socket_path.display()
            )));
        }
        Ok(Self { socket_path })
    }

    /// Creates a client pointing at an explicit socket path.
    #[must_use]
    pub fn from_socket_path(socket_path: impl Into<PathBuf>) -> Self {
        Self {
            socket_path: socket_path.into(),
        }
    }

    /// Returns the socket path this client connects to.
    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Queries global cursor coordinates via `j/cursorpos`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] on malformed or oversized replies.
    pub fn cursor_pos(&self) -> Result<CursorPos, PlatformError> {
        let body = self.request("j/cursorpos")?;
        parse_cursor_pos(&body)
    }

    /// Queries the currently focused window via `j/activewindow`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] on malformed or oversized replies.
    pub fn active_window(&self) -> Result<Option<ActiveWindow>, PlatformError> {
        let body = self.request("j/activewindow")?;
        parse_active_window(&body)
    }

    /// Queries connected monitors via `j/monitors`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] on malformed or oversized replies.
    pub fn monitors(&self) -> Result<Vec<MonitorInfo>, PlatformError> {
        let body = self.request("j/monitors")?;
        parse_monitors(&body)
    }

    /// Executes a Hyprland `keyword` command (legacy Hyprland ≤0.56 dynamic binds).
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] when Hyprland does not respond with `"ok"`.
    pub fn keyword(&self, expr: &str) -> Result<(), PlatformError> {
        let reply = self.request(&format!("keyword {expr}"))?;
        let trimmed = reply.trim();
        if trimmed == "ok" {
            Ok(())
        } else {
            Err(PlatformError::HyprlandProtocol(format!(
                "keyword `{expr}` failed: {trimmed}"
            )))
        }
    }

    /// Executes a Hyprland Lua snippet via `eval` (Hyprland 0.57+ IPC).
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] on transport errors or
    /// [`PlatformError::HyprlandProtocol`] when Hyprland does not respond with `"ok"`.
    pub fn eval_lua(&self, script: &str) -> Result<(), PlatformError> {
        let reply = self.request(&format!("eval {script}"))?;
        let trimmed = reply.trim();
        if trimmed == "ok" {
            Ok(())
        } else {
            Err(PlatformError::HyprlandProtocol(format!(
                "eval failed: {trimmed}"
            )))
        }
    }

    fn request(&self, command: &str) -> Result<String, PlatformError> {
        let mut stream = UnixStream::connect(&self.socket_path).map_err(|err| {
            PlatformError::HyprlandUnavailable(format!(
                "connect {}: {err}",
                self.socket_path.display()
            ))
        })?;
        stream
            .set_read_timeout(Some(IPC_TIMEOUT))
            .map_err(|err| PlatformError::HyprlandUnavailable(err.to_string()))?;
        stream
            .set_write_timeout(Some(IPC_TIMEOUT))
            .map_err(|err| PlatformError::HyprlandUnavailable(err.to_string()))?;
        stream
            .write_all(command.as_bytes())
            .map_err(|err| PlatformError::HyprlandUnavailable(err.to_string()))?;

        let mut bytes = Vec::new();
        stream
            .take(MAX_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| {
                if matches!(
                    err.kind(),
                    std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
                ) {
                    PlatformError::Timeout
                } else {
                    PlatformError::HyprlandUnavailable(err.to_string())
                }
            })?;

        if bytes.len() as u64 > MAX_RESPONSE_BYTES {
            return Err(PlatformError::HyprlandProtocol(format!(
                "response exceeded {MAX_RESPONSE_BYTES} byte limit"
            )));
        }

        String::from_utf8(bytes)
            .map_err(|err| PlatformError::HyprlandProtocol(format!("non-UTF-8 response: {err}")))
    }
}

/// Parses JSON returned by Hyprland's `j/cursorpos`.
///
/// # Errors
/// Returns [`PlatformError::HyprlandProtocol`] if JSON parsing fails.
pub fn parse_cursor_pos(json: &str) -> Result<CursorPos, PlatformError> {
    serde_json::from_str(json)
        .map_err(|err| PlatformError::HyprlandProtocol(format!("cursorpos JSON: {err}")))
}

/// Parses JSON returned by Hyprland's `j/activewindow`.
///
/// Returns `Ok(None)` when Hyprland reports `{}` (no active window).
///
/// # Errors
/// Returns [`PlatformError::HyprlandProtocol`] if JSON parsing fails.
pub fn parse_active_window(json: &str) -> Result<Option<ActiveWindow>, PlatformError> {
    let win: ActiveWindow = serde_json::from_str(json)
        .map_err(|err| PlatformError::HyprlandProtocol(format!("activewindow JSON: {err}")))?;
    if win.address.is_empty() && win.pid == 0 && win.class.is_empty() && win.title.is_empty() {
        return Ok(None);
    }
    Ok(Some(win))
}

/// Parses JSON returned by Hyprland's `j/monitors`.
///
/// # Errors
/// Returns [`PlatformError::HyprlandProtocol`] if JSON parsing fails.
pub fn parse_monitors(json: &str) -> Result<Vec<MonitorInfo>, PlatformError> {
    serde_json::from_str(json)
        .map_err(|err| PlatformError::HyprlandProtocol(format!("monitors JSON: {err}")))
}

/// Returns whether the given window metadata looks like Path of Exile 2.
#[must_use]
pub fn is_poe2_window(win: &ActiveWindow) -> bool {
    let class = win.class.to_ascii_lowercase();
    let title = win.title.to_ascii_lowercase();
    class.contains(POE2_STEAM_APP_ID)
        || class.contains("pathofexile")
        || title.contains("path of exile 2")
}

/// Converts a global cursor coordinate into monitor-local logical coordinates
/// for `OverlayPlacement::Rect` combined with `ExclusiveZone::Ignore`.
#[must_use]
pub fn translate_to_output(
    global_x: f32,
    global_y: f32,
    output_x: f32,
    output_y: f32,
    width: f32,
    height: f32,
) -> OverlayRect {
    OverlayRect {
        x: global_x - output_x,
        y: global_y - output_y,
        width,
        height,
    }
}

/// Selects the monitor under `cursor` (falling back to the focused monitor) and
/// returns its name and a clamped monitor-local overlay rectangle.
#[must_use]
pub fn placement_for_cursor(
    cursor: CursorPos,
    monitors: &[MonitorInfo],
    popup_width: f32,
    popup_height: f32,
) -> (Option<String>, OverlayRect) {
    let selected = monitors
        .iter()
        .find(|m| monitor_contains(m, cursor))
        .or_else(|| monitors.iter().find(|m| m.focused))
        .or_else(|| monitors.first());

    let Some(mon) = selected else {
        return (
            None,
            translate_to_output(cursor.x, cursor.y, 0.0, 0.0, popup_width, popup_height),
        );
    };

    #[allow(
        clippy::cast_precision_loss,
        reason = "monitor coordinates and dimensions fit comfortably in f32 mantissa"
    )]
    let (ox, oy, mw, mh) = (
        mon.x as f32,
        mon.y as f32,
        mon.width as f32,
        mon.height as f32,
    );
    let mut rect = translate_to_output(cursor.x, cursor.y, ox, oy, popup_width, popup_height);

    let scale = if mon.scale.is_finite() && mon.scale > 0.0 {
        mon.scale
    } else {
        1.0
    };
    let logical_w = mw / scale;
    let logical_h = mh / scale;
    if logical_w > 0.0 && logical_h > 0.0 {
        let max_x = (logical_w - popup_width).max(0.0);
        let max_y = (logical_h - popup_height).max(0.0);
        rect.x = rect.x.clamp(0.0, max_x);
        rect.y = rect.y.clamp(0.0, max_y);
    }

    (Some(mon.name.clone()), rect)
}

/// Expands `current` upward toward `target_height`, anchoring its bottom edge and clamping to screen.
#[must_use]
pub fn expand_rect_upward(
    current: OverlayRect,
    target_height: f32,
    monitor_logical_height: Option<f32>,
) -> OverlayRect {
    const SCREEN_MARGIN: f32 = 24.0;
    const MAX_EXPANDED_HEIGHT: f32 = 1040.0;

    let max_h = match monitor_logical_height {
        Some(mon_h) if mon_h.is_finite() && mon_h > 0.0 => {
            (mon_h - 2.0 * SCREEN_MARGIN).clamp(480.0, MAX_EXPANDED_HEIGHT)
        }
        _ => MAX_EXPANDED_HEIGHT,
    };
    let next_h = target_height.clamp(current.height, max_h);
    if next_h <= current.height + 0.5 {
        return current;
    }

    let bottom = current.y + current.height;
    let mut next_y = (bottom - next_h).max(SCREEN_MARGIN);
    if let Some(mon_h) = monitor_logical_height
        && mon_h.is_finite()
        && mon_h > 0.0
    {
        next_y = next_y.clamp(0.0, (mon_h - next_h - SCREEN_MARGIN).max(0.0));
    }

    OverlayRect {
        x: current.x,
        y: next_y,
        width: current.width,
        height: next_h,
    }
}

/// Converts a canonical `rune::Shortcut` string into Hyprland `(mods, key)` syntax.
#[must_use]
pub fn format_hyprland_shortcut(spec: &str) -> Option<(String, String)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key: Option<String> = None;

    for token in trimmed.split('+') {
        let part = token.trim().to_ascii_lowercase();
        if part.is_empty() {
            return None;
        }
        match part.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "option" => alt = true,
            "shift" => shift = true,
            "super" | "meta" | "logo" | "cmd" => super_key = true,
            other => {
                if key.is_some() {
                    return None;
                }
                key = Some(hyprland_key_name(other)?);
            }
        }
    }

    let mut mods = Vec::new();
    if ctrl {
        mods.push("CTRL");
    }
    if alt {
        mods.push("ALT");
    }
    if shift {
        mods.push("SHIFT");
    }
    if super_key {
        mods.push("SUPER");
    }
    Some((mods.join(" "), key?))
}

fn hyprland_key_name(name: &str) -> Option<String> {
    if let Some(letter) = name.strip_prefix("key").or(Some(name))
        && letter.len() == 1
        && letter.as_bytes()[0].is_ascii_alphabetic()
    {
        return Some(letter.to_ascii_uppercase());
    }
    if let Some(digit) = name.strip_prefix("digit").or(Some(name))
        && digit.len() == 1
        && digit.as_bytes()[0].is_ascii_digit()
    {
        return Some(digit.to_owned());
    }
    if let Some(num_str) = name.strip_prefix('f')
        && let Ok(num) = num_str.parse::<u8>()
        && (1..=24).contains(&num)
    {
        return Some(format!("F{num}"));
    }

    let mapped = match name {
        "escape" | "esc" => "Escape",
        "enter" | "return" => "Return",
        "space" => "space",
        "tab" => "Tab",
        "backspace" => "BackSpace",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "Prior",
        "pagedown" => "Next",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "printscreen" | "print" | "prtsc" => "Print",
        "minus" | "-" => "minus",
        "equal" | "=" => "equal",
        "comma" | "," => "comma",
        "period" | "." => "period",
        "slash" | "/" => "slash",
        "semicolon" | ";" => "semicolon",
        "quote" | "'" => "apostrophe",
        "bracketleft" | "[" => "bracketleft",
        "bracketright" | "]" => "bracketright",
        "backslash" | "\\" => "backslash",
        "backquote" | "`" => "grave",
        _ => return None,
    };
    Some(mapped.to_owned())
}

/// Formats a canonical shortcut spec as Hyprland 0.57+ Lua chord syntax (e.g. `"CTRL + ALT + D"`).
#[must_use]
pub fn format_hyprland_lua_chord(spec: &str) -> Option<String> {
    let (mods, key) = format_hyprland_shortcut(spec)?;
    if mods.is_empty() {
        Some(key)
    } else {
        Some(format!("{} + {key}", mods.replace(' ', " + ")))
    }
}

const LUA_POE2_CHECK_FN: &str = "local function __bargain_is_poe2() local w = hl.get_active_window(); if not w then return false end; local c = string.lower(w.class or \"\"); local t = string.lower(w.title or \"\"); return c:find(\"2694490\", 1, true) ~= nil or c:find(\"pathofexile\", 1, true) ~= nil or t:find(\"path of exile 2\", 1, true) ~= nil end;";

const LUA_UNBIND_SCRIPT: &str = "if _G.__bargain_poe2_hold_timer then pcall(function() _G.__bargain_poe2_hold_timer:set_enabled(false) end); _G.__bargain_poe2_hold_timer = nil end; if _G.__bargain_poe2_binds then for _, b in ipairs(_G.__bargain_poe2_binds) do pcall(function() b:remove() end) end; _G.__bargain_poe2_binds = {} end";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BindMode {
    LuaEval,
    LegacyKeyword,
}

/// Manages dynamic global keybinds registered directly via Hyprland's IPC socket.
///
/// Uses Hyprland 0.57+ Lua `eval` (`hl.bind` / `b:remove()`) so only binds owned by
/// `bargain_poe2` are touched, with automatic fallback to legacy `keyword` on older
/// Hyprland versions. Works for both physical keyboards and Wayland virtual keyboards.
pub struct HyprlandHotkeyManager {
    client: HyprlandClient,
    exe_path: String,
    mode: BindMode,
    registered: Vec<(String, String)>,
}

impl HyprlandHotkeyManager {
    /// Creates a dynamic Hyprland bind manager invoking `exe_path trigger ...`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandProtocol`] if `exe_path` contains invalid characters
    /// for a Hyprland `exec` expression or Lua string literal.
    pub fn new(client: HyprlandClient, exe_path: &Path) -> Result<Self, PlatformError> {
        let raw = exe_path.to_str().ok_or_else(|| {
            PlatformError::HyprlandProtocol("binary path is not valid UTF-8".into())
        })?;
        if raw.is_empty()
            || raw
                .chars()
                .any(|c| matches!(c, '\r' | '\n' | '\0' | ',' | ';' | '\'' | '"' | '\\'))
        {
            return Err(PlatformError::HyprlandProtocol(format!(
                "binary path contains characters unsupported in Hyprland binds: {raw}"
            )));
        }
        Ok(Self {
            client,
            exe_path: raw.to_owned(),
            mode: BindMode::LuaEval,
            registered: Vec::new(),
        })
    }

    /// Replaces all dynamic binds owned by this manager using `settings`.
    ///
    /// # Errors
    /// Returns [`PlatformError::HyprlandUnavailable`] or [`PlatformError::HyprlandProtocol`]
    /// if registering any bind fails.
    pub fn apply_settings(&mut self, settings: &AppSettings) -> Result<usize, PlatformError> {
        if self.mode == BindMode::LuaEval {
            let (script, count) = self.build_lua_apply_script(settings);
            match self.client.eval_lua(&script) {
                Ok(()) => return Ok(count),
                Err(PlatformError::HyprlandProtocol(msg)) if msg.contains("unknown request") => {
                    self.mode = BindMode::LegacyKeyword;
                }
                Err(err) => return Err(err),
            }
        }
        self.apply_legacy_keyword(settings)
    }

    /// Unbinds every shortcut previously registered by this manager (best-effort).
    pub fn unbind_all(&mut self) {
        match self.mode {
            BindMode::LuaEval => {
                let _ = self.client.eval_lua(LUA_UNBIND_SCRIPT);
            }
            BindMode::LegacyKeyword => {
                for (mods, key) in self.registered.drain(..) {
                    let _ = self.client.keyword(&format!("unbind {mods}, {key}"));
                }
            }
        }
    }

    fn build_lua_apply_script(&self, settings: &AppSettings) -> (String, usize) {
        let exe = if self.exe_path.contains(char::is_whitespace) {
            format!("'{}'", self.exe_path)
        } else {
            self.exe_path.clone()
        };

        let mut entries = Vec::new();
        let mut count = 0usize;

        if let Some(spec) = settings.hotkey_hold.as_deref()
            && let Some((mods, key)) = format_hyprland_shortcut(spec)
            && let Some(chord) = format_hyprland_lua_chord(spec)
        {
            let key_lower = key.to_ascii_lowercase();
            entries.push(format!(
                "hl.bind(\"{chord}\", function() if not __bargain_is_poe2() then return {{ ok = false }} end; hl.exec_cmd(\"{exe} trigger price-check-hold\"); if _G.__bargain_poe2_hold_timer then pcall(function() _G.__bargain_poe2_hold_timer:set_enabled(false) end) end; local t; t = hl.timer(function() if not (hl.is_key_down(\"{key_lower}\") or hl.is_key_down(\"{key}\")) then t:set_enabled(false); if _G.__bargain_poe2_hold_timer == t then _G.__bargain_poe2_hold_timer = nil end; hl.exec_cmd(\"{exe} trigger price-check-hold-release\") end end, {{ timeout = 30, type = \"repeat\" }}); _G.__bargain_poe2_hold_timer = t; return {{ ok = true }} end, {{ auto_consuming = true, description = \"bargain_poe2: Price Check (Hold)\" }})"
            ));
            let _ = mods;
            count += 1;
        }

        if let Some(spec) = settings.hotkey_locked.as_deref()
            && let Some(chord) = format_hyprland_lua_chord(spec)
        {
            entries.push(format!(
                "hl.bind(\"{chord}\", function() if not __bargain_is_poe2() then return {{ ok = false }} end; hl.exec_cmd(\"{exe} trigger price-check-locked\"); return {{ ok = true }} end, {{ auto_consuming = true, description = \"bargain_poe2: Price Check (Keep Open)\" }})"
            ));
            count += 1;
        }

        if let Some(spec) = settings.hotkey_settings.as_deref()
            && let Some(chord) = format_hyprland_lua_chord(spec)
        {
            entries.push(format!(
                "hl.bind(\"{chord}\", hl.dsp.exec_cmd(\"{exe} trigger settings\"), {{ description = \"bargain_poe2: Open Settings\" }})"
            ));
            count += 1;
        }

        if let Some(spec) = settings.hotkey_item_search.as_deref()
            && let Some(chord) = format_hyprland_lua_chord(spec)
        {
            entries.push(format!(
                "hl.bind(\"{chord}\", hl.dsp.exec_cmd(\"{exe} trigger item-search\"), {{ description = \"bargain_poe2: Item Search\" }})"
            ));
            count += 1;
        }

        for cmd in &settings.chat_commands {
            if crate::settings::is_valid_macro_id(&cmd.id)
                && let Some(spec) = cmd.hotkey.as_deref()
                && let Some(chord) = format_hyprland_lua_chord(spec)
            {
                let id = &cmd.id;
                entries.push(format!(
                    "hl.bind(\"{chord}\", function() if not __bargain_is_poe2() then return {{ ok = false }} end; hl.exec_cmd(\"{exe} trigger chat:{id}\"); return {{ ok = true }} end, {{ auto_consuming = true, description = \"bargain_poe2: Chat {id}\" }})"
                ));
                count += 1;
            }
        }

        for rx in &settings.regex_hotkeys {
            if crate::settings::is_valid_macro_id(&rx.id)
                && let Some(spec) = rx.hotkey.as_deref()
                && let Some(chord) = format_hyprland_lua_chord(spec)
            {
                let id = &rx.id;
                entries.push(format!(
                    "hl.bind(\"{chord}\", function() if not __bargain_is_poe2() then return {{ ok = false }} end; hl.exec_cmd(\"{exe} trigger regex:{id}\"); return {{ ok = true }} end, {{ auto_consuming = true, description = \"bargain_poe2: Regex {id}\" }})"
                ));
                count += 1;
            }
        }

        let script = format!(
            "{LUA_POE2_CHECK_FN} if _G.__bargain_poe2_hold_timer then pcall(function() _G.__bargain_poe2_hold_timer:set_enabled(false) end); _G.__bargain_poe2_hold_timer = nil end; if _G.__bargain_poe2_binds then for _, b in ipairs(_G.__bargain_poe2_binds) do pcall(function() b:remove() end) end end; _G.__bargain_poe2_binds = {{ {} }}",
            entries.join(", ")
        );
        (script, count)
    }

    fn apply_legacy_keyword(&mut self, settings: &AppSettings) -> Result<usize, PlatformError> {
        self.unbind_all();
        let exe = if self.exe_path.contains(char::is_whitespace) {
            format!("\"{}\"", self.exe_path)
        } else {
            self.exe_path.clone()
        };
        let mut count = 0usize;

        if let Some(spec) = settings.hotkey_hold.as_deref()
            && let Some((mods, key)) = format_hyprland_shortcut(spec)
        {
            self.client.keyword(&format!(
                "bindn {mods}, {key}, exec, {exe} trigger price-check-hold"
            ))?;
            self.client.keyword(&format!(
                "bindrn {mods}, {key}, exec, {exe} trigger price-check-hold-release"
            ))?;
            self.record_registered(mods, key);
            count += 1;
        }

        if let Some(spec) = settings.hotkey_locked.as_deref()
            && let Some((mods, key)) = format_hyprland_shortcut(spec)
        {
            self.client.keyword(&format!(
                "bindn {mods}, {key}, exec, {exe} trigger price-check-locked"
            ))?;
            self.record_registered(mods, key);
            count += 1;
        }

        if let Some(spec) = settings.hotkey_settings.as_deref()
            && let Some((mods, key)) = format_hyprland_shortcut(spec)
        {
            self.client
                .keyword(&format!("bind {mods}, {key}, exec, {exe} trigger settings"))?;
            self.record_registered(mods, key);
            count += 1;
        }

        if let Some(spec) = settings.hotkey_item_search.as_deref()
            && let Some((mods, key)) = format_hyprland_shortcut(spec)
        {
            self.client.keyword(&format!(
                "bind {mods}, {key}, exec, {exe} trigger item-search"
            ))?;
            self.record_registered(mods, key);
            count += 1;
        }

        for cmd in &settings.chat_commands {
            if crate::settings::is_valid_macro_id(&cmd.id)
                && let Some(spec) = cmd.hotkey.as_deref()
                && let Some((mods, key)) = format_hyprland_shortcut(spec)
            {
                self.client.keyword(&format!(
                    "bindn {mods}, {key}, exec, {exe} trigger chat:{}",
                    cmd.id
                ))?;
                self.record_registered(mods, key);
                count += 1;
            }
        }

        for rx in &settings.regex_hotkeys {
            if crate::settings::is_valid_macro_id(&rx.id)
                && let Some(spec) = rx.hotkey.as_deref()
                && let Some((mods, key)) = format_hyprland_shortcut(spec)
            {
                self.client.keyword(&format!(
                    "bindn {mods}, {key}, exec, {exe} trigger regex:{}",
                    rx.id
                ))?;
                self.record_registered(mods, key);
                count += 1;
            }
        }

        Ok(count)
    }

    fn record_registered(&mut self, mods: String, key: String) {
        if !self.registered.iter().any(|(m, k)| m == &mods && k == &key) {
            self.registered.push((mods, key));
        }
    }
}

impl Drop for HyprlandHotkeyManager {
    fn drop(&mut self) {
        self.unbind_all();
    }
}

impl crate::traits::HotkeyBackend for HyprlandHotkeyManager {
    fn apply_settings(&mut self, settings: &AppSettings) -> Result<usize, PlatformError> {
        Self::apply_settings(self, settings)
    }

    fn unbind_all(&mut self) {
        Self::unbind_all(self);
    }
}

fn monitor_contains(mon: &MonitorInfo, cursor: CursorPos) -> bool {
    if mon.width == 0 || mon.height == 0 {
        return false;
    }
    #[allow(
        clippy::cast_precision_loss,
        reason = "monitor coordinates and dimensions fit comfortably in f32 mantissa"
    )]
    let (x0, y0, w, h) = (
        mon.x as f32,
        mon.y as f32,
        mon.width as f32,
        mon.height as f32,
    );
    let scale = if mon.scale.is_finite() && mon.scale > 0.0 {
        mon.scale
    } else {
        1.0
    };
    let x1 = x0 + (w / scale);
    let y1 = y0 + (h / scale);
    cursor.x >= x0 && cursor.x < x1 && cursor.y >= y0 && cursor.y < y1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cursor_active_window_and_monitors() {
        let cursor = parse_cursor_pos(r#"{"x": 2120, "y": 540}"#).unwrap();
        assert_eq!(
            cursor,
            CursorPos {
                x: 2120.0,
                y: 540.0
            }
        );

        assert_eq!(parse_active_window("{}").unwrap(), None);

        let win = parse_active_window(
            r#"{"address":"0x123","class":"steam_app_2694490","title":"Path of Exile 2","pid":4242,"monitor":1,"xwayland":true,"fullscreen":2}"#,
        )
        .unwrap()
        .unwrap();
        assert!(is_poe2_window(&win));
        assert!(win.xwayland);

        let monitors = parse_monitors(
            r#"[
                {"id":0,"name":"DP-1","x":0,"y":0,"width":1920,"height":1080,"scale":1.0,"focused":false},
                {"id":1,"name":"DP-2","x":1920,"y":0,"width":2560,"height":1440,"scale":1.0,"focused":true}
            ]"#,
        )
        .unwrap();
        assert_eq!(monitors.len(), 2);

        let (name, rect) = placement_for_cursor(cursor, &monitors, 420.0, 300.0);
        assert_eq!(name.as_deref(), Some("DP-2"));
        assert_eq!(
            rect,
            OverlayRect {
                x: 200.0,
                y: 540.0,
                width: 420.0,
                height: 300.0,
            }
        );
    }

    #[test]
    fn clamps_overlay_inside_monitor_bounds() {
        let monitors = vec![MonitorInfo {
            id: 0,
            name: "DP-1".into(),
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale: 1.0,
            focused: true,
        }];
        let (_, rect) = placement_for_cursor(
            CursorPos {
                x: 1900.0,
                y: 1050.0,
            },
            &monitors,
            400.0,
            300.0,
        );
        assert_eq!(rect.x, 1520.0);
        assert_eq!(rect.y, 780.0);
    }

    #[test]
    fn expand_rect_upward_anchors_bottom_and_clamps_to_screen() {
        let base = OverlayRect {
            x: 600.0,
            y: 520.0,
            width: 640.0,
            height: 440.0,
        };
        let grown = expand_rect_upward(base, 820.0, Some(1080.0));
        assert_eq!(grown.x, 600.0);
        assert_eq!(grown.width, 640.0);
        assert_eq!(grown.height, 820.0);
        assert_eq!(grown.y, 140.0);
        assert_eq!(grown.y + grown.height, base.y + base.height);

        let clamped_top = expand_rect_upward(
            OverlayRect {
                x: 600.0,
                y: 100.0,
                width: 640.0,
                height: 440.0,
            },
            860.0,
            Some(1080.0),
        );
        assert_eq!(clamped_top.y, 24.0);
        assert_eq!(clamped_top.height, 860.0);

        let short_mon = expand_rect_upward(base, 1000.0, Some(720.0));
        assert_eq!(short_mon.height, 672.0);
        assert_eq!(short_mon.y, 24.0);

        let noop = expand_rect_upward(grown, 600.0, Some(1080.0));
        assert_eq!(noop, grown);
    }

    #[test]
    fn rejects_invalid_json_with_protocol_error() {
        let err = parse_cursor_pos("not json").unwrap_err();
        assert!(matches!(err, PlatformError::HyprlandProtocol(_)));
    }

    #[test]
    fn detects_poe2_variants_and_rejects_unrelated_windows() {
        let wayland_win = ActiveWindow {
            class: "PathOfExileSteam.exe".into(),
            title: "Game".into(),
            ..ActiveWindow::default()
        };
        let other_win = ActiveWindow {
            class: "firefox".into(),
            title: "Browser".into(),
            ..ActiveWindow::default()
        };
        assert!(is_poe2_window(&wayland_win));
        assert!(!is_poe2_window(&other_win));
    }

    #[test]
    fn formats_hyprland_shortcuts_accurately() {
        assert_eq!(
            format_hyprland_shortcut("ctrl+d"),
            Some(("CTRL".into(), "D".into()))
        );
        assert_eq!(format_hyprland_lua_chord("ctrl+d"), Some("CTRL + D".into()));
        assert_eq!(
            format_hyprland_shortcut("ctrl+alt+d"),
            Some(("CTRL ALT".into(), "D".into()))
        );
        assert_eq!(
            format_hyprland_lua_chord("ctrl+alt+d"),
            Some("CTRL + ALT + D".into())
        );
        assert_eq!(format_hyprland_lua_chord("f5"), Some("F5".into()));
        assert_eq!(
            format_hyprland_shortcut("super+shift+f12"),
            Some(("SHIFT SUPER".into(), "F12".into()))
        );
        assert_eq!(
            format_hyprland_shortcut("ctrl+space"),
            Some(("CTRL".into(), "space".into()))
        );
        assert_eq!(
            format_hyprland_shortcut("ctrl+printscreen"),
            Some(("CTRL".into(), "Print".into()))
        );
        assert_eq!(format_hyprland_shortcut(""), None);
        assert_eq!(format_hyprland_shortcut("ctrl+alt"), None);
        assert_eq!(format_hyprland_shortcut("ctrl+unknownkey"), None);
    }

    #[test]
    fn hotkey_manager_uses_lua_eval_and_cleans_up_on_drop() {
        use std::os::unix::net::UnixListener;
        use std::sync::{Arc, Mutex};
        use std::thread;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join(".socket.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);

        let srv = thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap();
                seen_srv
                    .lock()
                    .unwrap()
                    .push(String::from_utf8(buf[..n].to_vec()).unwrap());
                stream.write_all(b"ok").unwrap();
            }
        });

        let client = HyprlandClient::from_socket_path(&sock_path);
        let mut mgr =
            HyprlandHotkeyManager::new(client, Path::new("/opt/bargain_poe2/bin")).unwrap();
        assert_eq!(mgr.apply_settings(&AppSettings::default()).unwrap(), 6);

        let rebound = AppSettings {
            hotkey_hold: Some("alt+f".into()),
            hotkey_locked: None,
            hotkey_settings: None,
            hotkey_item_search: None,
            chat_commands: Vec::new(),
            regex_hotkeys: Vec::new(),
            ..AppSettings::default()
        };
        assert_eq!(mgr.apply_settings(&rebound).unwrap(), 1);
        drop(mgr);
        srv.join().unwrap();

        let cmds = seen.lock().unwrap().clone();
        assert!(cmds[0].starts_with("eval local function __bargain_is_poe2()"));
        assert!(cmds[0].contains("hl.get_active_window()"));
        assert!(cmds[0].contains("if not __bargain_is_poe2() then return { ok = false } end;"));
        assert!(cmds[0].contains("return { ok = true }"));
        assert!(cmds[0].contains("hl.bind(\"CTRL + D\", function() if not __bargain_is_poe2() then return { ok = false } end; hl.exec_cmd(\"/opt/bargain_poe2/bin trigger price-check-hold\")"));
        assert!(cmds[0].contains(
            "hl.timer(function() if not (hl.is_key_down(\"d\") or hl.is_key_down(\"D\"))"
        ));
        assert!(cmds[0].contains("price-check-hold-release"));
        assert!(cmds[0].contains(
            "{ auto_consuming = true, description = \"bargain_poe2: Price Check (Hold)\" }"
        ));
        assert!(cmds[0].contains("hl.bind(\"CTRL + ALT + D\", function() if not __bargain_is_poe2() then return { ok = false } end; hl.exec_cmd(\"/opt/bargain_poe2/bin trigger price-check-locked\"); return { ok = true } end, { auto_consuming = true"));
        assert!(cmds[0].contains("hl.bind(\"CTRL + ALT + S\", hl.dsp.exec_cmd(\"/opt/bargain_poe2/bin trigger settings\")"));
        assert!(cmds[0].contains("hl.bind(\"CTRL + space\", hl.dsp.exec_cmd(\"/opt/bargain_poe2/bin trigger item-search\")"));
        assert!(cmds[0].contains("hl.bind(\"F5\", function() if not __bargain_is_poe2() then return { ok = false } end; hl.exec_cmd(\"/opt/bargain_poe2/bin trigger chat:hideout\"); return { ok = true } end, { auto_consuming = true"));
        assert!(cmds[0].contains("trigger chat:leave"));
        assert!(cmds[1].contains("b:remove()"));
        assert!(cmds[1].contains("hl.bind(\"ALT + F\""));
        assert_eq!(cmds[2], format!("eval {LUA_UNBIND_SCRIPT}"));
    }

    #[test]
    fn hotkey_manager_falls_back_to_legacy_keyword_when_eval_unknown() {
        use std::os::unix::net::UnixListener;
        use std::sync::{Arc, Mutex};
        use std::thread;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join(".socket.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_srv = Arc::clone(&seen);

        let srv = thread::spawn(move || {
            for idx in 0..13 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap();
                seen_srv
                    .lock()
                    .unwrap()
                    .push(String::from_utf8(buf[..n].to_vec()).unwrap());
                let reply = if idx == 0 {
                    b"unknown request".as_slice()
                } else {
                    b"ok".as_slice()
                };
                stream.write_all(reply).unwrap();
            }
        });

        let client = HyprlandClient::from_socket_path(&sock_path);
        let mut mgr =
            HyprlandHotkeyManager::new(client, Path::new("/opt/bargain_poe2/bin")).unwrap();
        let settings = AppSettings {
            chat_commands: Vec::new(),
            regex_hotkeys: Vec::new(),
            ..AppSettings::default()
        };
        assert_eq!(mgr.apply_settings(&settings).unwrap(), 4);

        let rebound = AppSettings {
            hotkey_hold: Some("alt+f".into()),
            hotkey_locked: None,
            hotkey_settings: None,
            hotkey_item_search: None,
            ..settings
        };
        assert_eq!(mgr.apply_settings(&rebound).unwrap(), 1);
        drop(mgr);
        srv.join().unwrap();

        let cmds = seen.lock().unwrap().clone();
        assert!(cmds[0].starts_with("eval "));
        assert_eq!(
            cmds[1],
            "keyword bindn CTRL, D, exec, /opt/bargain_poe2/bin trigger price-check-hold"
        );
        assert_eq!(
            cmds[2],
            "keyword bindrn CTRL, D, exec, /opt/bargain_poe2/bin trigger price-check-hold-release"
        );
        assert_eq!(
            cmds[3],
            "keyword bindn CTRL ALT, D, exec, /opt/bargain_poe2/bin trigger price-check-locked"
        );
        assert_eq!(
            cmds[4],
            "keyword bind CTRL ALT, S, exec, /opt/bargain_poe2/bin trigger settings"
        );
        assert_eq!(
            cmds[5],
            "keyword bind CTRL, space, exec, /opt/bargain_poe2/bin trigger item-search"
        );
        assert_eq!(cmds[6], "keyword unbind CTRL, D");
        assert_eq!(cmds[7], "keyword unbind CTRL ALT, D");
        assert_eq!(cmds[8], "keyword unbind CTRL ALT, S");
        assert_eq!(cmds[9], "keyword unbind CTRL, space");
        assert_eq!(
            cmds[10],
            "keyword bindn ALT, F, exec, /opt/bargain_poe2/bin trigger price-check-hold"
        );
        assert_eq!(
            cmds[11],
            "keyword bindrn ALT, F, exec, /opt/bargain_poe2/bin trigger price-check-hold-release"
        );
        assert_eq!(cmds[12], "keyword unbind ALT, F");
    }
}
