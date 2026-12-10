#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-r11: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(usage\\-scan\\):\\ parse\\ only\\ new\\ or\\ changed\\ transcript\\ files'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r11-stage-1-report.md'
FILES = [
    'crates/ralphy-usage-scan/src/memo.rs',
    'crates/ralphy-usage-scan/src/lib.rs',
    'crates/ralphy-usage-scan/src/claude.rs',
    'crates/ralphy-usage-scan/src/codex.rs',
    'crates/ralphy-usage-scan/src/walk.rs',
    'crates/ralphy-daemon/src/usage.rs',
    'crates/ralphy-daemon/src/usage/vendors.rs',
    'crates/ralphy-daemon/src/routes/api_usage.rs',
    'crates/ralphy-daemon/src/routes.rs',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-usage-scan --locked', expect={'C1.1': 'an_unchanged_file_is_not_parsed_again', 'C1.2': 'a_changed_file_is_parsed_again', 'C1.3': 'a_file_older_than_since_is_not_parsed', 'C1.4': 'a_memo_scan_returns_the_records_of_a_full_scan', 'C1.5': 'a_removed_file_leaves_the_memo'}, timeout=5400)
V.assert_grep_nonzero('^## Measurement', ['docs/plans/epics-1271-1220-1116-1232-r11-stage-1-report.md'])
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
