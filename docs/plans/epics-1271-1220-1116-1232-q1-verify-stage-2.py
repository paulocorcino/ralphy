#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-q1: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(cli\\):\\ ralphy\\ quota\\ read\\ prints\\ a\\ vendor\\-neutral\\ quota\\ reading'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-q1-stage-2-report.md'
FILES = [
    'crates/ralphy-cli/src/quota.rs',
    'crates/ralphy-cli/src/quota/tests.rs',
    'crates/ralphy-cli/src/cli.rs',
    'crates/ralphy-cli/src/main.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/quota.read.json',
    'crates/xtask/tests/ui_contract/reply_fields.rs',
    'docs/adr/0040-agent-adapter-onboarding-contract.md',
    'docs/adr/0098-the-daemon-shows-the-plan-quota-each-vendor-cli-reports.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'quota_read_prints_the_shared_reply', 'C2.2': 'an_agent_without_a_read_out_prints_none', 'C2.3': 'a_failed_quota_read_prints_its_reason_only'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked', expect={'C2.4': 'every_ok_fixture_carries_its_json_in_the_field_the_daemon_uses'}, timeout=5400)
grep('C2.5', '## Amendment 8(.|\\n)*ralphy quota read(.|\\n)*has_quota', ['docs/adr/0040-agent-adapter-onboarding-contract.md'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
