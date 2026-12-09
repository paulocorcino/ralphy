#!/usr/bin/env python3
"""Stage 1 of shared-host-1123-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = "^refactor\\(cli\\):\\ one\\ function\\ finds\\ the\\ port\\ of\\ this\\ account's\\ daemon"
REPORT = 'docs/plans/shared-host-1123-a-stage-1-report.md'
FILES = [
    'crates/ralphy-cli/src/daemon/locate.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/daemon/describe.rs',
    'crates/ralphy-cli/src/daemon/restart.rs',
    'crates/ralphy-cli/src/daemon/confirm.rs',
    'crates/ralphy-cli/src/daemon/first_start.rs',
    'crates/ralphy-cli/src/doctor/probe.rs',
    'crates/ralphy-cli/src/host.rs',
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
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C1.1': 'daemon_port_reads_the_recorded_port', 'C1.2': 'daemon_port_defaults_to_7257'}, timeout=5400)
grep("C1.3", 'port_from_args', ['crates/ralphy-cli/src/daemon/describe.rs', 'crates/ralphy-cli/src/daemon/restart.rs', 'crates/ralphy-cli/src/daemon/confirm.rs', 'crates/ralphy-cli/src/doctor/probe.rs', 'crates/ralphy-cli/src/host.rs', 'crates/ralphy-cli/src/daemon.rs'], want=False)
grep("C1.4", 'DEFAULT_PORT', 'crates/ralphy-cli/src/daemon/first_start.rs', want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
