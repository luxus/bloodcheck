//! PoE 2 Distilled Emotion anointment decoder backed by Blood `bargain_core`.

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

/// Decodes `"Allocates <Notable>"` into its three Distilled Emotion names.
#[must_use]
pub fn decode_anointment(mod_text: &str) -> Option<[&'static str; 3]> {
    crate::blood_bridge::decode_anointment(EMBEDDED_ANOINTMENTS_JSON, mod_text)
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
