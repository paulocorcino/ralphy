#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ the\\ neighbor\\ routes\\ and\\ the\\ neighbor\\ search'
REPORT = 'docs/plans/shared-host-1123-e-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/neighbors.rs',
    'crates/ralphy-daemon/src/neighbors/tests.rs',
    'crates/ralphy-daemon/src/routes/api_neighbor.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/routes/guard.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/tests/neighbors.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/cli/tests/daemon_cmd.rs',
    'docs/ARCHITECTURE.md',
    'docs/adr/0032-daemon-mode-supervised-launcher.md',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'the_neighbor_route_answers_name_avatar_and_port_without_a_login', 'C1.2': 'a_hidden_daemon_answers_404_on_the_neighbor_route', 'C1.3': 'two_daemons_list_each_other', 'C1.4': 'a_hidden_neighbor_is_not_listed', 'C1.5': 'a_forwarded_request_gets_no_neighbors', 'C1.6': 'a_silent_port_does_not_slow_the_list', 'C1.7': 'the_list_is_kept_for_30_seconds'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C1.8': 'hide_from_neighbors_on_and_off_toggle_the_marker'}, timeout=5400)
V.run_proofs('cargo nextest run -p xtask --locked -E "test(every_cited_route_is_served)"', expect={'C1.9': 'every_cited_route_is_served'}, timeout=3600)
grep("C1.10", '[Nn]eighbor.*\\(planned', 'docs/ARCHITECTURE.md', want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
