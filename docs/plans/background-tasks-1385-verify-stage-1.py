#!/usr/bin/env python3
"""Stage 1 of background-tasks-1385: the fold keeps a console working (Claude, agy)."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# The parent's session points CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

SPLIT = r"^refactor\(agent-state\): split the fold files before the background rule$"
FEAT = r"^feat\(agent-state\): a background task keeps the console working$"
REPORT = "docs/plans/background-tasks-1385-stage-1-report.md"

V.assert_clean_tree()
V.assert_commit_present(SPLIT)
V.assert_commit_present(FEAT)
V.assert_only_files_touched(
    [
        "crates/ralphy-adapter-support/src/agent_state.rs",
        "crates/ralphy-adapter-support/src/agent_state/fold.rs",
        "crates/ralphy-adapter-support/src/agent_state/tests.rs",
        "crates/ralphy-daemon/src/agent_state/fold.rs",
        "crates/ralphy-daemon/src/agent_state/fold/console.rs",
        "crates/ralphy-daemon/src/agent_state.rs",
        "crates/ralphy-daemon/src/agent_state/tail.rs",
        "crates/ralphy-daemon/src/agent_state/tests.rs",
    ],
    subject=SPLIT,
)
V.assert_only_files_touched(
    [
        "crates/ralphy-adapter-support/src/agent_state.rs",
        "crates/ralphy-adapter-support/src/agent_state/fold.rs",
        "crates/ralphy-adapter-support/src/agent_state/tests.rs",
        "crates/ralphy-daemon/src/agent_state/fold.rs",
        "crates/ralphy-daemon/src/agent_state/fold/console.rs",
        "crates/ralphy-daemon/src/agent_state.rs",
        "crates/ralphy-daemon/src/agent_state/tail.rs",
        "crates/ralphy-daemon/src/agent_state/antigravity.rs",
        "crates/ralphy-daemon/tests/fixtures/antigravity_agent_state_mapping.json",
        "crates/ralphy-agent-claude/tests/fixtures/agent_state_mapping.json",
        "crates/ralphy-cli/src/hook.rs",
        "crates/ralphy-cli/src/hook/tests.rs",
        "crates/ralphy-daemon/src/session/manager/agent_status.rs",
        "crates/ralphy-daemon/src/session/manager/tests/agent_state.rs",
        "crates/ralphy-daemon/src/session/manager/tests/agent_state/background.rs",
        "crates/ralphy-daemon/src/attention/tests.rs",
        REPORT,
    ],
    subject=FEAT,
)

CRATES = "-p ralphy-adapter-support -p ralphy-agent-claude -p ralphy-cli -p ralphy-daemon"
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate(f"cargo clippy --locked {CRATES} --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_gate("npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates", timeout=1800)

V.assert_grep_nonzero(r"pub use fold::", ["crates/ralphy-adapter-support/src/agent_state.rs"])  # C1.1
V.run_proofs(
    f"cargo nextest run --locked {CRATES} --no-fail-fast -E "
    '"package(ralphy-adapter-support) | package(ralphy-agent-claude)'
    " | (package(ralphy-cli) & test(/hook/))"
    ' | (package(ralphy-daemon) & test(/agent_state|attention/))"',
    expect={
        "C1.2": "the_status_line_counts_claude_background_tasks",
        "C1.3": "a_stop_without_background_tasks_writes_no_background_key",
        "C1.4": "an_agy_stop_that_is_not_fully_idle_is_busy",
        "C1.5": "a_turn_end_with_background_tasks_keeps_working",
        "C1.6": "fold_matches_the_shared_mapping_fixture",
        "C1.7": "fold_matches_the_claude_mapping_fixture",
        "C1.8": "the_last_subagent_end_after_the_turn_end_is_done",
        "C1.9": "a_session_boundary_closes_open_subagents",
        "C1.10": "the_antigravity_map_matches_its_fixture",
        "C1.11": "a_stop_that_is_not_fully_idle_reads_background_task",
        "C1.12": "the_agent_block_carries_the_background_count",
        "C1.13": "a_stop_with_background_tasks_is_not_a_turn_end",
        "C1.15": "a_subagent_end_behind_a_wait_keeps_the_wait",
    },
    timeout=3600,
)
V.run_proof("cargo run -q -p xtask -- oversized --check", expect=[], check="C1.14", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
