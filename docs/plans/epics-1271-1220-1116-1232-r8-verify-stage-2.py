#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r8: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ agent\\ state\\ keeps\\ the\\ model\\ and\\ the\\ current\\ tool'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r8-stage-2-report.md'
FILES = [
    'crates/ralphy-cli/src/hook.rs',
    'crates/ralphy-cli/src/hook/tests.rs',
    'crates/ralphy-adapter-support/src/agent_state.rs',
    'crates/ralphy-daemon/src/agent_state/fold.rs',
    'crates/ralphy-daemon/src/agent_state.rs',
    'crates/ralphy-daemon/src/session/manager/agent_status.rs',
    'crates/ralphy-daemon/src/session/manager/tests/agent_state.rs',
    'docs/adr/0085-the-daemon-keeps-one-attention-list.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'the_hook_status_line_keeps_the_model'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.2': 'the_agent_state_shows_the_model_and_the_current_tool', 'C2.3': 'the_current_tool_clears_when_the_tool_ends', 'C2.4': 'no_sessions_reply_carries_the_vendor_session_id'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
