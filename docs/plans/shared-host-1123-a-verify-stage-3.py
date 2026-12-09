#!/usr/bin/env python3
"""Stage 3 of shared-host-1123-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ install\\ chooses\\ a\\ free\\ port\\ once\\ and\\ keeps\\ it'
REPORT = 'docs/plans/shared-host-1123-a-stage-3-report.md'
FILES = [
    'crates/ralphy-cli/src/daemon/first_start/install_port.rs',
    'crates/ralphy-cli/src/daemon/first_start.rs',
    'crates/ralphy-cli/tests/verbs/daemon_cli.rs',
    'changelog.d/1124.md',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C3.1': 'choose_port_keeps_the_stored_port', 'C3.2': 'choose_port_keeps_the_running_daemons_port', 'C3.3': 'choose_port_takes_the_first_free_port_of_the_range', 'C3.4': 'choose_port_fails_when_the_range_is_full', 'C3.5': 'settle_port_writes_the_port_into_daemon_toml', 'C3.6': 'describe_reports_the_stored_port'}, timeout=5400)
grep("C3.7", r'^kind: ', 'changelog.d/1124.md', want=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', gate='proof-C3.7', timeout=3600, _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
