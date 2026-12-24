#!/usr/bin/env python3
"""Stage 1 of resources-1449-d: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ one\\ shared\\ subscription\\ per\\ peer\\ and\\ kind\\ \\(\\#1453\\)'
REPORT = 'docs/plans/resources-1449-d-stage-1-report.md'
FILES = ['crates/ralphy-daemon/src/peer/subscription.rs', 'crates/ralphy-daemon/src/peer/subscription/tests.rs', 'crates/ralphy-daemon/src/peer.rs']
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
V.assert_commit_present(SUBJECT, depth=60)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C1.1': 'two_holds_of_one_peer_share_one_upstream', 'C1.2': 'the_machine_union_merges_the_views', 'C1.3': 'the_upstream_ends_after_the_linger', 'C1.4': 'a_refused_open_is_unsupported_and_not_retried', 'C1.5': 'an_unreachable_peer_is_disconnected_and_dialed_again'}, timeout=5400)
grep('C1.6', 'nudge|wake', ['crates/ralphy-daemon/src/peer/subscription.rs'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
