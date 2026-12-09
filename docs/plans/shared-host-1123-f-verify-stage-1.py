#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-f: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ an\\ open\\ daemon\\ reports\\ a\\ neighbor\\ and\\ logs\\ it\\ once'
REPORT = 'docs/plans/shared-host-1123-f-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/api_security.rs',
    'crates/ralphy-daemon/src/routes/api_security/store.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/neighbors.rs',
    'crates/ralphy-daemon/tests/neighbor_warning.rs',
]
GLOBS = []


def grep(cid: str, pattern: str, rel, *, want: bool) -> bool:
    rx = re.compile(pattern, re.MULTILINE)
    hits = []
    rels = [rel] if isinstance(rel, str) else rel
    paths = [p for r in rels for p in (sorted(TREE.glob(r)) if any(c in r for c in '*?[') else [TREE / r])]
    for p in paths:
        for f in ([q for q in p.rglob('*') if q.is_file()] if p.is_dir() else [p]):
            if f.is_file() and rx.search(f.read_text(encoding='utf-8', errors='replace')):
                hits.append(str(f.relative_to(TREE)))
    ok = bool(hits) if want else not hits
    return V._record(cid, ok, '' if ok else f'/{pattern}/ in {rel}: {hits[:5] or "no match"}')


def touched_by_globs() -> list[str]:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'an_open_daemon_with_a_neighbor_reports_the_warning', 'C1.2': 'a_daemon_with_a_login_reports_no_neighbor_warning', 'C1.3': 'an_open_daemon_alone_reports_no_neighbor_warning', 'C1.4': 'the_neighbor_warning_is_logged_once'}, timeout=5400)
grep("C1.5", 'hyper|/api/neighbor', 'crates/ralphy-daemon/src/routes/api_security.rs', want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
