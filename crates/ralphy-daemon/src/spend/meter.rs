//! The `token_meter` split: the running accumulator and the view the document
//! carries.

use ralphy_pricing::TokenCounts;
use serde::{Deserialize, Serialize};

use super::share::share_of;

/// The canonical `token_meter` split the operator already reads in the terminal
/// (`↑` input, `⚡` cache-read, `❄` cache-write, `↓` output): the raw counts, and
/// the same split as four addressable parts. The glyphs mirror `fmt_meter` of the
/// CLI (`ralphy-cli/src/ui/render/meter.rs`), which the daemon must not depend on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TokenMeter {
    pub input: u64,
    pub cache_read: u64,
    pub cache_creation: u64,
    pub output: u64,
    pub total: u64,
    /// The same four counts, always all four and always in the canonical order,
    /// so the surface can lay the split out as rows without knowing the
    /// vocabulary. A zero part is KEPT — an absent `⚡` would read as "no cache
    /// column exists" rather than "nothing was reused".
    pub parts: Vec<MeterPart>,
}

/// One kind of token in the meter, carrying its own glyph, name and share so a
/// renderer needs no table of its own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeterPart {
    /// `input` | `cache_read` | `cache_creation` | `output`.
    pub key: String,
    /// `↑` | `⚡` | `❄` | `↓`.
    pub glyph: String,
    /// `input` | `cache read` | `cache write` | `output`.
    pub name: String,
    pub tokens: u64,
    /// This kind's share of the meter's total, `0.0..=1.0` — for a bar's width.
    pub share: f64,
}

/// The four running token counts. Crate-private: the document's [`TokenMeter`]
/// is a view of this, with the share of each part.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Counts {
    pub(crate) input: u64,
    pub(crate) cache_read: u64,
    pub(crate) cache_creation: u64,
    pub(crate) output: u64,
    pub(crate) total: u64,
}

impl Counts {
    /// The canonical order and vocabulary, in one place: `↑` input, `⚡`
    /// cache-read (hot reuse), `❄` cache-write (cold store), `↓` output.
    const KINDS: [(&'static str, &'static str, &'static str); 4] = [
        ("input", "↑", "input"),
        ("cache_read", "⚡", "cache read"),
        ("cache_creation", "❄", "cache write"),
        ("output", "↓", "output"),
    ];

    fn of(&self, key: &str) -> u64 {
        match key {
            "input" => self.input,
            "cache_read" => self.cache_read,
            "cache_creation" => self.cache_creation,
            _ => self.output,
        }
    }

    pub(crate) fn add(&mut self, tokens: &TokenCounts) {
        self.input += tokens.input;
        self.cache_read += tokens.cache_read;
        self.cache_creation += tokens.cache_creation;
        self.output += tokens.output;
        self.total += tokens.total();
    }

    pub(crate) fn render(self) -> TokenMeter {
        let parts = Self::KINDS
            .iter()
            .map(|(key, glyph, name)| {
                let tokens = self.of(key);
                MeterPart {
                    key: (*key).to_owned(),
                    glyph: (*glyph).to_owned(),
                    name: (*name).to_owned(),
                    tokens,
                    share: share_of(tokens, self.total),
                }
            })
            .collect::<Vec<_>>();
        TokenMeter {
            input: self.input,
            cache_read: self.cache_read,
            cache_creation: self.cache_creation,
            output: self.output,
            total: self.total,
            parts,
        }
    }
}
