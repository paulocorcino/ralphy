#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-g: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(host\\):\\ a\\ Windows\\ host\\ has\\ a\\ peer\\ per\\ account\\ on\\ its\\ own\\ port'
REPORT = 'docs/plans/shared-host-1123-g-stage-1-report.md'
FILES = [
    'crates/ralphy-cli/src/host/pair/tests/add_windows.rs',
    'crates/ralphy-cli/src/host/pair/tests.rs',
    'crates/ralphy-daemon/src/peer/client.rs',
    'changelog.d/1129.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C1.1': 'add_to_a_windows_host_writes_the_port_describe_reports', 'C1.2': 'add_to_a_host_that_reports_a_socket_writes_peer_socket'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.3': 'a_hello_from_another_daemon_is_refused_and_names_both_ids'}, timeout=5400)
grep("C1.4", r'^kind: ', 'changelog.d/1129.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C1.4', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
