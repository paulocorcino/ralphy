#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-q2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ a\\ switch\\ turns\\ the\\ plan\\ quota\\ of\\ a\\ daemon\\ off'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q2-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/src/dispatch/verb.rs',
    'crates/ralphy-daemon/src/routes/ws_command.rs',
    'crates/ralphy-daemon/src/routes/ws_command/quota_verbs.rs',
    'crates/ralphy-daemon/src/routes/ws_command/quota_verbs/tests.rs',
    'crates/ralphy-daemon/src/wording.rs',
    'assets/wording/daemon.json',
    'crates/ralphy-daemon/ui-tests/fixtures/quota.enable.json',
    'crates/ralphy-daemon/assets/ui/wb-quota-setting.ts',
    'crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/wb-quota.ts',
    'crates/ralphy-daemon/ui-tests/wb-quota-setting.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'changelog.d/1118.md',
]


def grep(cid: str, pattern: str, rels: list, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for rel in rels:
        p = TREE / rel
        for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
            if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rels}: {hits[:5] or "no match"}')


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C3.1': 'the_quota_enable_verb_writes_the_daemon_setting', 'C3.2': 'the_quota_enable_reply_is_the_shared_reply'}, timeout=5400)
V.run_proofs('node --test crates/ralphy-daemon/ui-tests', expect={'C3.3': 'the plan quota switch sends quota.enable', 'C3.4': 'a daemon with the reading off shows no ring'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked', expect={'C3.5': 'message_types_without_a_shared_reply_match_the_baseline'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='C3.6', timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
