#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-s4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ the\\ setup\\ status\\ and\\ its\\ end\\ reach\\ every\\ page'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s4-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/routes/api_setup.rs',
    'crates/ralphy-daemon/src/routes/api_setup/status.rs',
    'crates/ralphy-daemon/src/routes/presence.rs',
    'crates/ralphy-daemon/src/routes/audit_layer.rs',
    'crates/ralphy-daemon/tests/setup_status.rs',
    'crates/ralphy-daemon/src/tests/setup_push.rs',
    'crates/ralphy-daemon/src/tests.rs',
    'docs/ARCHITECTURE.md',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/setup/state.rs',
    'crates/ralphy-daemon/tests/setup_routes/main.rs',
    'crates/ralphy-daemon/tests/setup_routes/routes.rs',
    'crates/ralphy-daemon/tests/setup_routes/status.rs',
    'crates/ralphy-daemon/ui-tests/fixtures/api-setup-dismiss.json',
    'crates/ralphy-daemon/ui-tests/fixtures/api-setup-status.json',
    'crates/ralphy-daemon/ui-tests/fixtures/setup.dirty.json',
    'crates/ralphy-daemon/ui-tests/wb-setup-replies.test.mjs',
]
GLOBS = [
]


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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_setup_status_needs_no_setup_cookie', 'C1.2': 'the_setup_status_is_behind_the_bind_policy', 'C1.3': 'the_setup_status_holds_no_code', 'C1.4': 'dismissing_the_setup_marks_it_done', 'C1.5': 'the_end_of_the_setup_pushes_setup_dirty'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
