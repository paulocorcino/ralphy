#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-s6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(cli\\):\\ a\\ shared\\ host\\ starts\\ its\\ daemon\\ for\\ the\\ browser\\ setup'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s6-stage-2-report.md'
FILES = [
    'crates/ralphy-cli/src/daemon/shared_host.rs',
    'crates/ralphy-cli/src/daemon/shared_host/tests.rs',
    'crates/ralphy-cli/src/daemon/first_start/install_port.rs',
    'crates/ralphy-cli/src/daemon/first_start.rs',
    'crates/ralphy-cli/tests/verbs/daemon_posture.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.1': 'require_login_with_a_pending_setup_starts', 'C2.2': 'require_login_without_an_authenticator_refuses_to_start', 'C2.3': 'install_on_a_shared_host_with_a_pending_setup_starts_the_daemon', 'C2.4': 'install_on_a_shared_host_with_a_done_setup_keeps_the_refusal'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
