//! The skip half of [`super::event_to_runevent`]: the events that leave an
//! issue undelivered while the run goes on (ADR-0022 split of `event.rs`).

use super::{parse_u64_list, EventFields, RunEvent, SkipKind};

/// Map a skip message to its [`RunEvent`], or `None` for any other message.
pub(super) fn skip_runevent(message: &str, number: u64, fields: &EventFields) -> Option<RunEvent> {
    match message {
        ralphy_core::emit::BLOCKED_BY_OPEN_MSG => Some(RunEvent::Skipped {
            number,
            kind: SkipKind::BlockedBy,
            label: None,
            blockers: parse_u64_list(fields.blockers.as_deref()),
        }),
        // Every blocker is closed, but the work of one is on another branch
        // (ADR-0045): `label` is the reason, with the blocker and the branch.
        ralphy_core::emit::BLOCKER_OFF_BRANCH_MSG => Some(RunEvent::Skipped {
            number,
            kind: SkipKind::BlockedBy,
            label: fields.reason.clone(),
            blockers: parse_u64_list(fields.blockers.as_deref()),
        }),
        // A human gate (`ready-for-human`/`HITL`) sits in the issue's path: the
        // chain is parked until a person acts, but the run continues. `on` names
        // the issue(s) the operator must clear (ADR-0014).
        ralphy_core::emit::BLOCKED_WAITING_HUMAN_MSG => Some(RunEvent::HumanBlocked {
            number,
            on: parse_u64_list(fields.human_blockers.as_deref()),
        }),
        ralphy_core::emit::STOP_BEFORE_LABEL_MSG => Some(RunEvent::Skipped {
            number,
            kind: SkipKind::StopBefore,
            label: None,
            blockers: Vec::new(),
        }),
        // A human-return label (`ready-for-human`/`HITL`, `needs-info`,
        // `needs-triage`, `wontfix`, `triage-agent`) outranks the queue label: the
        // issue is skipped with the parking label named and the queue continues
        // (ADR-0016).
        ralphy_core::emit::HUMAN_RETURN_LABEL_MSG => Some(RunEvent::Skipped {
            number,
            kind: SkipKind::HumanReturn,
            label: fields.label.clone(),
            blockers: Vec::new(),
        }),
        // The verify gate stayed red after the repair budget: the issue is left
        // open and the queue marches on (ADR-0011). Surfaced as a skip so the miss
        // is visible in the live card and the final counts.
        ralphy_core::emit::VERIFY_GATE_FAILED_MSG => Some(RunEvent::Skipped {
            number,
            kind: SkipKind::VerifyFailed,
            label: None,
            blockers: Vec::new(),
        }),
        // The agent left a working tree outside the project (ADR-0100 D6): the
        // issue is left open and the queue goes on, as on a red verify gate.
        ralphy_core::emit::AGENT_WORKTREE_OUTSIDE_MSG => Some(RunEvent::Skipped {
            number,
            kind: SkipKind::AgentWorktreeOutside,
            label: None,
            blockers: Vec::new(),
        }),
        _ => None,
    }
}
