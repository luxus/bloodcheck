//! Pure Rust Path of Exile 2 clipboard item parser foundation.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

/// Separator line used by PoE 2 clipboard item text.
pub const SECTION_SEPARATOR: &str = "--------";

/// Item rarity classification parsed from the clipboard header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
    Currency,
    Gem,
    DivinationCard,
    Unknown,
}

/// A parsed PoE 2 item with unrecognised lines retained for diagnostics.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedItem {
    /// Item rarity, when present in the header.
    pub rarity: Option<Rarity>,
    /// Raw sections separated by [`SECTION_SEPARATOR`].
    pub sections: Vec<String>,
    /// Lines that the parser did not classify.
    pub unparsed: Vec<String>,
}

/// Splits raw PoE 2 clipboard text into non-empty trimmed sections.
///
/// Handles both LF and CRLF line endings without panicking on arbitrary UTF-8.
#[must_use]
pub fn parse_raw_sections(input: &str) -> Vec<&str> {
    let mut sections = Vec::new();
    let mut start = 0usize;
    let mut cursor = 0usize;

    for line in input.split_inclusive('\n') {
        let trimmed_line = line.trim_end_matches(['\r', '\n']);
        if trimmed_line == SECTION_SEPARATOR {
            if let Some(chunk) = input.get(start..cursor) {
                let trimmed = chunk.trim();
                if !trimmed.is_empty() {
                    sections.push(trimmed);
                }
            }
            start = cursor + line.len();
        }
        cursor += line.len();
    }

    if let Some(tail) = input.get(start..) {
        let trimmed = tail.trim();
        if !trimmed.is_empty() {
            sections.push(trimmed);
        }
    }

    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_crlf_and_lf_sections_without_separators() {
        let sample = "Item Class: Rings\r\nRarity: Rare\r\n--------\r\nItem Level: 82\n--------\n";
        let sections = parse_raw_sections(sample);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0], "Item Class: Rings\r\nRarity: Rare");
        assert_eq!(sections[1], "Item Level: 82");
    }

    #[test]
    fn empty_or_separator_only_input_yields_no_sections() {
        assert_eq!(parse_raw_sections(""), [] as [&str; 0]);
        assert_eq!(parse_raw_sections("   \n--------\r\n   "), [] as [&str; 0]);
    }

    #[test]
    fn preserves_utf8_content_without_panicking() {
        let input = "Name: Æther\n--------\n+12% Qualität — ✦";
        let sections = parse_raw_sections(input);
        assert_eq!(sections, vec!["Name: Æther", "+12% Qualität — ✦"]);
    }
}
