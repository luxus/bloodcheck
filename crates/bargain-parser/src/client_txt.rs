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

/// Parses all recognised events from a multi-line `Client.txt` chunk.
#[must_use]
pub fn parse_client_log_chunk(chunk: &str) -> Vec<ClientLogEvent> {
    chunk.lines().filter_map(parse_client_log_line).collect()
}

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
}
