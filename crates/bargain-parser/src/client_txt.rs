//! Pure line parser for Path of Exile 2 `Client.txt` log files.

use serde::{Deserialize, Serialize};

/// Meaningful events extracted from PoE 2's `Client.txt`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientLogEvent {
    WindowFocusGained,
    WindowFocusLost,
    AreaEntered { area: String },
    IncomingWhisper { from: String, message: String },
    OutgoingWhisper { to: String, message: String },
}

/// Parses a single line from `Client.txt`, returning `None` for unrelated lines.
#[must_use]
pub fn parse_client_log_line(line: &str) -> Option<ClientLogEvent> {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::parse_client_log_line(line)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.contains("[WINDOW] Gained focus") {
            return Some(ClientLogEvent::WindowFocusGained);
        }
        if trimmed.contains("[WINDOW] Lost focus") {
            return Some(ClientLogEvent::WindowFocusLost);
        }

        let body = strip_log_prefix(trimmed)?;

        if let Some(rest) = body.strip_prefix(": You have entered ") {
            let area = rest.trim_end_matches('.').trim();
            if !area.is_empty() {
                return Some(ClientLogEvent::AreaEntered {
                    area: area.to_owned(),
                });
            }
        }

        if let Some(rest) = body.strip_prefix("@From ")
            && let Some((from, msg)) = rest.split_once(':')
        {
            return Some(ClientLogEvent::IncomingWhisper {
                from: from.trim().to_owned(),
                message: msg.trim().to_owned(),
            });
        }

        if let Some(rest) = body.strip_prefix("@To ")
            && let Some((to, msg)) = rest.split_once(':')
        {
            return Some(ClientLogEvent::OutgoingWhisper {
                to: to.trim().to_owned(),
                message: msg.trim().to_owned(),
            });
        }

        None
    }
}

/// Strips an optional leading `<GUILD> ` prefix and surrounding whitespace from a whisper sender.
#[must_use]
pub fn clean_whisper_sender(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix('<')
        && let Some((_, rest)) = after_open.split_once('>')
    {
        return rest.trim();
    }
    trimmed
}

/// Builds user-action clipboard reply templates for an incoming trade whisper.
///
/// Returns an empty list if the cleaned sender name is empty or contains CR/LF/NUL.
#[must_use]
pub fn whisper_reply_templates(sender: &str) -> Vec<(&'static str, String)> {
    let name = clean_whisper_sender(sender);
    if name.is_empty() || name.contains(['\r', '\n', '\0']) {
        return Vec::new();
    }
    vec![
        ("Invite", format!("/invite {name}")),
        ("1 min", format!("@{name} 1 min, finishing map!")),
        ("Sold", format!("@{name} Sorry, already sold.")),
        ("Thanks", format!("@{name} Thanks for the trade!")),
    ]
}

/// Parses all recognised events from a multi-line `Client.txt` chunk.
#[must_use]
pub fn parse_client_log_chunk(chunk: &str) -> Vec<ClientLogEvent> {
    chunk.lines().filter_map(parse_client_log_line).collect()
}

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn strip_log_prefix(line: &str) -> Option<&str> {
    if let Some(idx) = line.find("] ") {
        let after_bracket = line.get(idx + 2..)?;
        if let Some(at_idx) = after_bracket.find('@') {
            return after_bracket.get(at_idx..);
        }
        if let Some(colon_idx) = after_bracket.find(": ") {
            return after_bracket.get(colon_idx..);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_focus_area_and_whispers() {
        let chunk = "\
2026/12/20 14:30:01 123456 9abc [INFO Client 42] [WINDOW] Gained focus\n\
2026/12/20 14:30:05 123490 9abc [INFO Client 42] : You have entered Saints End Monastery Hideout.\n\
2026/12/20 14:30:10 123520 9abc [INFO Client 42] @From <GUILD> Exile: hi, I want to buy your Brood Coat\n\
2026/12/20 14:30:12 123540 9abc [INFO Client 42] @To Exile: sure, inviting\n\
2026/12/20 14:30:20 123600 9abc [INFO Client 42] [WINDOW] Lost focus\n\
unrelated log noise\n";

        let events = parse_client_log_chunk(chunk);
        assert_eq!(
            events,
            vec![
                ClientLogEvent::WindowFocusGained,
                ClientLogEvent::AreaEntered {
                    area: "Saints End Monastery Hideout".into(),
                },
                ClientLogEvent::IncomingWhisper {
                    from: "<GUILD> Exile".into(),
                    message: "hi, I want to buy your Brood Coat".into(),
                },
                ClientLogEvent::OutgoingWhisper {
                    to: "Exile".into(),
                    message: "sure, inviting".into(),
                },
                ClientLogEvent::WindowFocusLost,
            ]
        );
    }

    #[test]
    fn builds_whisper_templates_and_rejects_control_chars() {
        assert_eq!(clean_whisper_sender("<GUILD> Exile"), "Exile");
        assert_eq!(clean_whisper_sender("  PlainName "), "PlainName");

        let templates = whisper_reply_templates("<TRADE> Kaelen");
        assert_eq!(templates.len(), 4);
        assert_eq!(templates[0], ("Invite", "/invite Kaelen".into()));
        assert_eq!(
            templates[1],
            ("1 min", "@Kaelen 1 min, finishing map!".into())
        );
        assert_eq!(
            templates[2],
            ("Sold", "@Kaelen Sorry, already sold.".into())
        );
        assert_eq!(
            templates[3],
            ("Thanks", "@Kaelen Thanks for the trade!".into())
        );

        let empty: Vec<(&str, String)> = Vec::new();
        assert_eq!(whisper_reply_templates(""), empty);
        assert_eq!(whisper_reply_templates("<G>   "), empty);
        assert_eq!(whisper_reply_templates("Bad\nName"), empty);
        assert_eq!(whisper_reply_templates("Bad\0Name"), empty);
    }
}
