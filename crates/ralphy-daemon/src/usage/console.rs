//! The usage of one console: the interactive records of its vendor session,
//! summed and priced. The vendor session id can resume that session, so it
//! stays here: the usage carries only the sums.

use ralphy_pricing::{PriceTable, TokenCounts};

/// The tokens a console spent, in the words of a run's token block.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ConsoleTokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

/// The usage a console row shows: its tokens, and their cost when every model
/// has a price.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ConsoleUsage {
    pub tokens: ConsoleTokens,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// The usage of vendor session `session` in the interactive `records`, or
/// `None` when no record of it has a token count.
pub(crate) fn console_usage(
    records: &[serde_json::Value],
    session: &str,
    prices: &PriceTable,
) -> Option<ConsoleUsage> {
    let mut tokens = ConsoleTokens::default();
    let mut cost = Some(0.0);
    let mut matched = false;
    for (agent, model, counts) in records.iter().filter_map(|r| counted(r, session)) {
        matched = true;
        tokens.input += counts.input;
        tokens.output += counts.output;
        tokens.cache_read += counts.cache_read;
        tokens.cache_write += counts.cache_creation;
        let model_cost = prices.cost_usd(ralphy_pricing::price_key(agent, model), &counts);
        cost = cost.zip(model_cost).map(|(sum, one)| sum + one);
    }
    matched.then_some(ConsoleUsage {
        tokens,
        cost_usd: cost,
    })
}

/// The agent, the model and the token counts of `record` when it belongs to
/// vendor session `session` and has a token count.
fn counted<'r>(
    record: &'r serde_json::Value,
    session: &str,
) -> Option<(&'r str, &'r str, TokenCounts)> {
    let text = |key: &str| record.get(key).and_then(serde_json::Value::as_str);
    if text("session_id")? != session {
        return None;
    }
    let block = record.get("tokens")?;
    let count = |key: &str| block.get(key).and_then(serde_json::Value::as_u64);
    let counts = TokenCounts {
        input: count("input")?,
        output: count("output")?,
        cache_read: count("cache_read").unwrap_or(0),
        cache_creation: count("cache_creation").unwrap_or(0),
    };
    Some((
        text("agent").unwrap_or(""),
        text("model").unwrap_or(""),
        counts,
    ))
}
