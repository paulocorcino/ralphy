#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r11: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ a\\ console\\ shows\\ its\\ tokens\\ and\\ cost'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r11-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/usage/console.rs',
    'crates/ralphy-daemon/src/usage.rs',
    'crates/ralphy-daemon/src/routes/api_sessions.rs',
    'crates/ralphy-daemon/src/tests/console_usage.rs',
    'crates/ralphy-daemon/src/tests.rs',
    'crates/ralphy-daemon/assets/ui/wb-consoles-view-rows.ts',
    'crates/ralphy-daemon/assets/ui/globals-sessions.d.ts',
    'crates/ralphy-daemon/ui-tests/wb-consoles-view.test.mjs',
    'changelog.d/1270.md',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'a_console_shows_its_tokens_and_cost_when_its_session_id_matches', 'C2.2': 'a_console_with_no_matching_records_has_no_usage', 'C2.3': 'no_sessions_reply_with_usage_carries_the_vendor_session_id'}, timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.4': 'a console row shows its tokens and cost'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.5', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
