//! The `grok` section of `.ralphy/settings.json` (ADR-0010). The core stores the
//! section as opaque JSON; this adapter owns its schema.

/// The settings of `--agent grok`.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GrokSettings {
    /// The queue goes on with paid use after the plan ends. Off, it stops at
    /// 100 % of the plan, as at a limit.
    // ADR-0114 D10.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_paid_usage: bool,
    /// Local-only opt-in: a run whose guard did not prove it works goes on
    /// instead of being refused. Set only with `ralphy config set` on this machine.
    // ADR-0072 D6 and ADR-0114 D8.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub run_without_guard_proof_i_understand_the_risk: bool,
}

impl GrokSettings {
    /// The settings-file section this struct lives under.
    pub const SECTION: &'static str = "grok";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_opt_ins_are_off_and_an_unused_section_stays_empty() {
        let unset: GrokSettings = serde_json::from_str("{}").expect("an empty section");
        assert!(!unset.allow_paid_usage);
        assert!(!unset.run_without_guard_proof_i_understand_the_risk);
        assert_eq!(serde_json::to_string(&unset).expect("JSON"), "{}");
    }
}
