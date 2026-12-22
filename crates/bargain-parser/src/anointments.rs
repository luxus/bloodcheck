//! PoE 2 Distilled Emotion anointment decoder backed by EE2 `stats.ndjson` data.

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use std::collections::HashMap;
#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
use std::sync::OnceLock;

const EMBEDDED_ANOINTMENTS_JSON: &str = include_str!("../data/anointments.json");

/// Official PoE 2 Distilled Emotion names indexed by EE2's `oils` integer IDs.
pub const EMOTION_NAMES: &[&str; 13] = &[
    "Diluted Liquid Ire",
    "Diluted Liquid Guilt",
    "Diluted Liquid Greed",
    "Liquid Paranoia",
    "Liquid Envy",
    "Liquid Disgust",
    "Liquid Despair",
    "Concentrated Liquid Fear",
    "Concentrated Liquid Suffering",
    "Concentrated Liquid Isolation",
    "Potent Liquid Melancholy",
    "Potent Liquid Ferocity",
    "Potent Liquid Contempt",
];

#[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
fn anointment_map() -> &'static HashMap<String, [u8; 3]> {
    static MAP: OnceLock<HashMap<String, [u8; 3]>> = OnceLock::new();
    MAP.get_or_init(|| serde_json::from_str(EMBEDDED_ANOINTMENTS_JSON).unwrap_or_default())
}

/// Decodes `"Allocates <Notable>"` into its three Distilled Emotion names.
#[must_use]
pub fn decode_anointment(mod_text: &str) -> Option<[&'static str; 3]> {
    #[cfg(all(target_os = "linux", feature = "blood-engine"))]
    {
        crate::blood_bridge::decode_anointment(EMBEDDED_ANOINTMENTS_JSON, mod_text)
    }
    #[cfg(not(all(target_os = "linux", feature = "blood-engine")))]
    {
        let trimmed = mod_text
            .trim()
            .strip_suffix(" (enchant)")
            .unwrap_or(mod_text.trim())
            .trim();
        let notable = trimmed
            .strip_prefix("Allocates ")
            .or_else(|| trimmed.strip_prefix("allocates "))?
            .trim()
            .to_ascii_lowercase();
        let &[a, b, c] = anointment_map().get(&notable)?;
        Some([
            *EMOTION_NAMES.get(usize::from(a))?,
            *EMOTION_NAMES.get(usize::from(b))?,
            *EMOTION_NAMES.get(usize::from(c))?,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_known_poe2_anointment() {
        let oils = decode_anointment("Allocates Beef (enchant)").unwrap();
        assert_eq!(
            oils,
            [
                "Concentrated Liquid Fear",
                "Liquid Disgust",
                "Concentrated Liquid Fear"
            ]
        );
        assert!(decode_anointment("+50 to maximum Life").is_none());
    }
}
