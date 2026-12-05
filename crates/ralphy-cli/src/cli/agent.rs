//! The one agent selector of the CLI: `--agent` of every verb, and the
//! auto-selection order of `init` and `triage`.

use clap::ValueEnum;

/// The CLI's own agent-selector enum so `clap` stays a CLI concern; the composition
/// root maps it to the boxed `&dyn Agent` it hands the core (docs/adr/0004 D1).
#[derive(Copy, Clone, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum CliAgent {
    Claude,
    Codex,
    Copilot,
    // The binary is `cursor-agent`/`agent` (ADR-0042 D14); the SELECTOR is the
    // vendor's name, as with every other adapter.
    Cursor,
    Kimi,
    // The ADR-0005 contract and the documented invocation are `--agent opencode`
    // (one word). Clap would otherwise derive the kebab-cased `open-code` from the
    // variant name; pin the spelling and keep that derivation as an alias.
    #[value(name = "opencode", alias = "open-code")]
    OpenCode,
    Antigravity,
}

impl CliAgent {
    /// ORDER IS LOAD-BEARING: `init`/`triage` auto-selection takes the FIRST
    /// logged-in agent in this array (`init::run::select_agent`,
    /// `triage::select_triage_agent`). `Copilot` stays after the first four so a
    /// no-flag `ralphy init`/`triage` keeps its vendor on a machine where several
    /// are logged in. A NEWCOMER GOES LAST, for the same reason.
    pub(crate) const ALL: [CliAgent; 7] = [
        CliAgent::Claude,
        CliAgent::Codex,
        CliAgent::Kimi,
        CliAgent::OpenCode,
        CliAgent::Copilot,
        CliAgent::Cursor,
        CliAgent::Antigravity,
    ];

    pub(crate) fn cli_name(self) -> &'static str {
        match self {
            CliAgent::Claude => "claude",
            CliAgent::Codex => "codex",
            CliAgent::Copilot => "copilot",
            CliAgent::Cursor => "cursor",
            CliAgent::Kimi => "kimi",
            CliAgent::OpenCode => "opencode",
            CliAgent::Antigravity => "antigravity",
        }
    }

    /// Whether this agent's adapter can consume image input. The VALUE lives as
    /// `ACCEPTS_IMAGES` in each adapter crate (ADR-0025 §4); this match only
    /// routes enum → crate, never hardcoding a capability here.
    pub(crate) fn accepts_images(self) -> bool {
        match self {
            CliAgent::Claude => ralphy_agent_claude::ACCEPTS_IMAGES,
            CliAgent::Codex => ralphy_agent_codex::ACCEPTS_IMAGES,
            CliAgent::Copilot => ralphy_agent_copilot::ACCEPTS_IMAGES,
            CliAgent::Cursor => ralphy_agent_cursor::ACCEPTS_IMAGES,
            CliAgent::Kimi => ralphy_agent_kimi::ACCEPTS_IMAGES,
            CliAgent::OpenCode => ralphy_agent_opencode::ACCEPTS_IMAGES,
            CliAgent::Antigravity => ralphy_agent_antigravity::ACCEPTS_IMAGES,
        }
    }
}
