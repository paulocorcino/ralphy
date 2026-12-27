//! What an engine or its program says about an error (ADR-0105 D17).

use std::fmt;

use serde::Serialize;

/// In bytes, the mark of a cut included.
const LONGEST: usize = 4 * 1024;
const CUT: &str = "…";

/// The words of an engine about an error, for the user who asked. It can name
/// anything of a container, so it goes in a reply and never in a log: it has no
/// `Display`, and its `Debug` does not show it.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct EngineText(Box<str>);

impl EngineText {
    /// `None` when `said` holds no text.
    pub(crate) fn of(said: &str) -> Option<Self> {
        let kept = |c: &char| !c.is_control() || matches!(c, '\n' | '\t');
        let text: String = said.chars().filter(kept).collect();
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if text.len() <= LONGEST {
            return Some(Self(text.into()));
        }
        let end = text.floor_char_boundary(LONGEST - CUT.len());
        let start = text.get(..end).unwrap_or_default();
        Some(Self(format!("{start}{CUT}").into()))
    }

    pub(crate) fn contains(&self, words: &str) -> bool {
        self.0.contains(words)
    }
}

impl fmt::Debug for EngineText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "EngineText({} bytes)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_of_an_engine_is_plain_and_has_a_limit() {
        let rows = [
            (" \r\n", None),
            ("one\r\n\ttwo\n", Some("one\n\ttwo".to_owned())),
            ("\u{1b}[31mred\0", Some("[31mred".to_owned())),
            (&"a".repeat(4096), Some("a".repeat(4096))),
            // The cut does not fall in a character.
            (&"é".repeat(2049), Some("é".repeat(2046) + "…")),
        ];
        for (said, wanted) in rows {
            let text = EngineText::of(said);
            assert!(!format!("{text:?}").contains("red"), "{text:?}");
            assert_eq!(text.map(|text| String::from(text.0)), wanted);
        }
    }
}
