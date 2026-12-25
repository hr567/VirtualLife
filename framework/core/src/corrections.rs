//! Explicit repairs layered over immutable original resource records.
//! Version 1 fixes malformed event fields and bounded questionnaire parsing;
//! the source catalog and machine-code observations remain unchanged.
pub const RULE_CORRECTIONS_VERSION: u16 = 1;

pub const EVENT_NODE_CORRECTIONS: [([u16; 6], [u16; 6]); 6] = [
    ([26288, 3, 0, 26289, 1, 607], [26288, 3, 26289, 1, 607, 0]),
    (
        [26289, 3, 26290, 8217, 607, 0],
        [26289, 4, 26290, 8217, 607, 0],
    ),
    (
        [21897, 3, 21898, 5504, 251, 0],
        [21897, 4, 21898, 5504, 251, 0],
    ),
    (
        [22327, 3, 22328, 5053, 143, 0],
        [22327, 4, 22328, 5053, 143, 0],
    ),
    (
        [26343, 3, 26344, 8231, 554, 0],
        [26343, 4, 26344, 8231, 554, 0],
    ),
    // The portrait mode and ID were joined into 1258. The next dialogue
    // explicitly uses portrait 258; unrelated dialogue 1258 is not this event.
    ([30120, 3, 30121, 1258, 0, 0], [30120, 3, 30121, 1, 258, 0]),
];

pub fn corrected_event_node(words: [u16; 6]) -> [u16; 6] {
    EVENT_NODE_CORRECTIONS
        .iter()
        .find(|(before, _)| *before == words)
        .map_or(words, |(_, after)| *after)
}

pub fn adult_turns_per_year(preset: u16) -> Result<i16, String> {
    match preset {
        130 => Ok(4),
        150 => Ok(5),
        210 => Ok(8),
        250 => Ok(10),
        290 => Ok(12),
        _ => Err("人生长度必须为130、150、210、250或290。".into()),
    }
}
