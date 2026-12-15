#!/usr/bin/env python3
"""Stage 3 of background-tasks-1385: OpenCode, Copilot and Codex follow their subagents."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# The parent's session points CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

FEAT = r"^feat\(agent-state\): OpenCode, Copilot and Codex follow their subagents$"
REPORT = "docs/plans/background-tasks-1385-stage-3-report.md"

V.assert_clean_tree()
V.assert_commit_present(FEAT)
V.assert_only_files_touched(
    [
        "crates/ralphy-daemon/src/agent_state/opencode.rs",
        "crates/ralphy-agent-opencode/src/status.rs",
        "crates/ralphy-agent-opencode/tests/fixtures/agent_state_mapping.json",
        "crates/ralphy-daemon/ui-tests/opencode-state-plugin.test.mjs",
        "assets/opencode/ralphy-state-plugin.js",
        "assets/opencode/ralphy-state-plugin-v2/index.js",
        "crates/ralphy-daemon/src/agent_state/codex.rs",
        "crates/ralphy-agent-codex/src/status.rs",
        "crates/ralphy-agent-codex/tests/fixtures/agent_state_mapping.json",
        "crates/ralphy-proc-util/src/hook_form.rs",
        "crates/ralphy-proc-util/src/hook_form/tests.rs",
        "crates/ralphy-daemon/src/agent_state/copilot.rs",
        "crates/ralphy-cli/src/cli/hook.rs",
        "crates/ralphy-cli/src/main.rs",
        "crates/ralphy-cli/src/hook.rs",
        "crates/ralphy-cli/src/hook/tests.rs",
        "changelog.d/1385.md",
        REPORT,
    ],
    subject=FEAT,
)

CRATES = (
    "-p ralphy-agent-opencode -p ralphy-agent-codex -p ralphy-proc-util -p ralphy-cli -p ralphy-daemon"
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate(f"cargo clippy --locked {CRATES} --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
V.run_gate("npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates", timeout=1800)
V.run_gate("npx -y oxlint@1.97.0 --deny-warnings crates/ralphy-daemon/ui-tests", timeout=900)

V.run_proofs(
    f"cargo nextest run --locked {CRATES} --no-fail-fast -E "
    '"package(ralphy-agent-opencode) | package(ralphy-agent-codex) | package(ralphy-proc-util)'
    " | (package(ralphy-cli) & test(/hook/))"
    ' | (package(ralphy-daemon) & test(/agent_state/))"',
    expect={
        "C3.1": "ralphy-agent-opencode status::tests::fold_matches_the_shared_mapping_fixture",
        "C3.2": "fold_matches_the_opencode_mapping_fixture",
        "C3.4": "ralphy-agent-codex status::tests::fold_matches_the_shared_mapping_fixture",
        "C3.5": "fold_matches_the_codex_mapping_fixture",
        "C3.6": "the_codex_status_events_include_the_subagent_events",
        "C3.7": "a_background_subagent_keeps_the_copilot_lead_working",
        "C3.8": "a_copilot_subagent_own_stop_does_not_end_it",
        "C3.9": "the_copilot_plugin_names_the_subagent_events",
        "C3.10": "the_event_argument_fills_a_missing_event_name",
        "C3.11": "the_payload_event_name_wins_over_the_argument",
        "C3.12": "hook_status_takes_an_event_argument",
    },
    timeout=3600,
)
V.run_proofs(
    "node --test crates/ralphy-daemon/ui-tests/opencode-state-plugin.test.mjs",
    expect={"C3.3": "a child session's busy and end lines carry its agent_id"},
    timeout=900,
)
V.run_proof("cargo run -q -p xtask -- changelog --check", expect=[], check="C3.13", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
