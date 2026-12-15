#!/usr/bin/env python3
"""Stage 2 of peer-cloud-1378-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ main\\ daemon\\ sends\\ only\\ for\\ the\\ peers\\ whose\\ cloud\\ claim\\ it\\ holds'
REPORT = 'docs/plans/peer-cloud-1378-b-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/peer/cloud_sender.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/claim.rs',
    'crates/ralphy-daemon/src/peer/cloud_sender/claim_tests.rs',
    'changelog.d/1380.md',
]
GLOBS = []


def grep(cid: str, pattern: str, rels: list, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    for rel in rels:
        for p in (sorted(TREE.glob(rel)) if any(c in rel for c in '*?[') else [TREE / rel]):
            for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
                if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                    hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rels}: {hits[:5] or "no match"}')


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.1': 'only_the_main_that_holds_the_claim_sends', 'C2.2': 'another_main_sends_after_the_claim_ends', 'C2.3': 'an_older_peer_that_answers_404_gets_no_send'}, timeout=5400)
grep('C2.4', 'cloud_sender::claim|mod claim;', ['crates/ralphy-daemon/src/peer/cloud_sender.rs'], want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=1800, gate='C2.5', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
