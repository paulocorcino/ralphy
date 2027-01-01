//! The model ids of Grok Build: the price key of an id, and the refusal of one.

/// What the vendor adds to an id for a level or a speed: `grok-4.7-high-fast`,
/// `claude-opus-5-thinking-low`. Longest first, so `-xhigh` is not `-high`.
const DECORATIONS: [&str; 7] = [
    "-thinking",
    "-medium",
    "-xhigh",
    "-high",
    "-fast",
    "-low",
    "-max",
];

/// What the vendor calls its own choice of a model.
const DEFAULT: &str = "default";

/// The price key of a model id: the id with no level and no speed.
pub fn price_key(id: &str) -> String {
    let mut key = id.trim();
    while let Some(shorter) = DECORATIONS
        .iter()
        .find_map(|tail| key.strip_suffix(tail))
        .filter(|rest| !rest.is_empty())
    {
        key = shorter;
    }
    key.to_owned()
}

/// The model a call worked with: the one the vendor named, else the one that
/// was asked for.
pub(crate) fn model_used(named: Option<&str>, asked: Option<&str>) -> String {
    let known = |id: &&str| *id != DEFAULT;
    price_key(named.filter(known).or(asked).unwrap_or(DEFAULT))
}

/// The refusal of a `--model` or an `--effort`, which a retry cannot heal.
pub(crate) fn refused_choice(log: &str) -> Option<anyhow::Error> {
    const MARKERS: [&str; 2] = ["Cannot use this model", "unknown effort level"];
    let error = crate::outcome::vendor_error(log)?;
    MARKERS
        .iter()
        .any(|marker| error.contains(marker))
        .then(|| anyhow::anyhow!("grok refused the model or the effort: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_key_has_no_level_and_no_speed() {
        for (id, key) in [
            ("grok-4.7", "grok-4.7"),
            ("grok-4.7-xhigh-fast", "grok-4.7"),
            ("composer-2.5-fast", "composer-2.5"),
            ("claude-opus-5-thinking-low", "claude-opus-5"),
            ("gpt-5.4-mini", "gpt-5.4-mini"),
            ("-fast", "-fast"),
        ] {
            assert_eq!(price_key(id), key, "{id}");
        }
    }

    #[test]
    fn the_model_the_vendor_named_wins_over_the_one_asked_for() {
        assert_eq!(model_used(Some("grok-4.7"), Some("grok-4.6")), "grok-4.7");
        assert_eq!(
            model_used(Some("default"), Some("grok-4.6-low")),
            "grok-4.6"
        );
        assert_eq!(model_used(None, None), "default");
    }

    #[test]
    fn a_refused_model_or_effort_is_told_in_the_words_of_the_vendor() {
        // Measured with 2.0.31, both with exit code 1.
        let model = "Error: Couldn't create session: Invalid params: \"Cannot use this model: \
                     no-such-model-x. Available models: default, grok-4.7-low\"";
        let effort = "Error: --effort/--reasoning-effort: unknown effort level 'silly'; use one \
                      of: low, medium, high, xhigh";
        for line in [model, effort] {
            let refusal = refused_choice(line).expect("a refusal").to_string();
            assert!(
                refusal.contains(line.trim_start_matches("Error: ")),
                "{refusal}"
            );
        }
        let quoted = format!("{{\"text\":\"{effort}\"}}");
        assert!(refused_choice(&quoted).is_none(), "a record is not stderr");
    }
}
