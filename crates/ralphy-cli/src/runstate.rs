//! The pure, transport-agnostic run model (ADR-0007 D6).
//!
//! A run's `tracing` event stream is folded into a [`RunState`] — the run title,
//! the issues and their per-issue [`IssueStatus`], the current/active issue, and
//! the terminal summary — by a **pure** function [`RunState::apply`]. The Telegram
//! worker renders a card from this model; the future ADR-0006 presenter can render
//! a terminal UI from the *same* model without depending on Telegram, which is why
//! this lives in its own module rather than inside `telegram`.
//!
//! The fold is unit-tested in isolation in the style of the adapters' `classify_*`
//! functions, so a drift between an event and the model that reads it fails a test
//! rather than silently breaking a display.
//!
//! Split three ways (ADR-0022): [`state`] holds the pure fold/state machine,
//! [`event`] the semantic-event mapper, [`fields`] the raw `tracing` field
//! extractor. This root keeps the cross-cutting branding helpers and the two
//! types shared by more than one submodule.

#[cfg(test)]
mod capture;
mod event;
mod fields;
#[cfg(test)]
mod roundtrip;
pub(crate) mod snapshot;
mod state;

pub(crate) use event::{event_to_runevent, RunEvent};
pub(crate) use fields::EventFields;
pub(crate) use state::{IssueEntry, IssueStatus, RunState, SleepState};
// `Counts`, `QueueRef`, and `fold` are not named via `crate::runstate::*` by any
// current consumer (only through `RunState::counts()`'s return type and
// `state.rs`'s own tests), but stay re-exported at this stable path per
// ADR-0022 rather than moved behind `state::` — a future consumer naming the
// type explicitly should not need to guess it lives in the private submodule.
#[expect(
    unused_imports,
    reason = "no consumer names these items at this path, but the path stays stable"
)]
pub(crate) use state::{fold, Counts, QueueRef};

/// The pool of branding header faces (human + animal). One is picked per run by a
/// hash of a stable seed (the run title), so the face is "random" across runs but
/// constant across every render of one run — an animated face would re-trigger
/// edits and trip Telegram's "message is not modified".
pub(crate) const HEADER_FACES: &[&str] = &[
    "🦊", "🐶", "🐱", "🦁", "🐯", "🐰", "🐻", "🐼", "🐨", "🐸", "🐵", "🦝", "🐺", "🦄", "🐷", "🐲",
    "🦉", "🦅", "🐢", "🐙", "🐳", "🐝", "🦋", "🐧", "🦦", "🦥", "🐹", "🐭", "🐮", "🐔",
];

/// Pick a stable header face for `seed` via a small FNV-1a hash, so the same seed
/// always maps to the same face — deterministic across runs and processes (unlike a
/// randomized hasher).
pub(crate) fn header_face(seed: &str) -> &'static str {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let faces = u64::try_from(HEADER_FACES.len()).unwrap_or(u64::MAX);
    let face = usize::try_from(h % faces).unwrap_or(0);
    HEADER_FACES.get(face).copied().unwrap_or_default()
}

/// The shared branding header used by both the console and the Telegram card:
/// `🦊 Ralphy - v0.1.0` — a stable per-run face (seeded by `seed`) plus the binary's
/// own version.
pub(crate) fn ralphy_header(seed: &str) -> String {
    format!(
        "{} Ralphy - v{}",
        header_face(seed),
        env!("CARGO_PKG_VERSION")
    )
}

/// Why an issue was skipped: a `blocked-by` dependency, a `stop-before` label, a
/// human-return label that outranks its queue label (ADR-0016), a verify gate
/// that stayed red after the runner's repair attempts (ADR-0011), or a working
/// tree the agent left outside the project (ADR-0100 D6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkipKind {
    BlockedBy,
    StopBefore,
    HumanReturn,
    VerifyFailed,
    AgentWorktreeOutside,
}

impl SkipKind {
    /// The wire name on an `issue.skipped` event (docs/events.md) and on the run
    /// snapshot's issue block (ADR-0047 §5) — one vocabulary, so the two cannot
    /// drift.
    pub(crate) fn skip_wire(self) -> &'static str {
        match self {
            SkipKind::BlockedBy => "blocked_by",
            SkipKind::StopBefore => "stop_before",
            SkipKind::HumanReturn => "human_return",
            SkipKind::VerifyFailed => "verify_failed",
            SkipKind::AgentWorktreeOutside => "agent_worktree_outside",
        }
    }
}

/// A normalized token-usage breakdown carried on a [`RunEvent`] for the live UI.
/// Single source of truth is [`ralphy_core::Usage`] (same four numeric fields +
/// priced `model`, ADR-0008 D4); the alias keeps the CLI-local import path so the
/// decoder and UI keep referring to it as `UsageLite`.
pub(crate) type UsageLite = ralphy_core::Usage;
