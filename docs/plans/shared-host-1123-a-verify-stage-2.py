#!/usr/bin/env python3
"""Stage 2 of shared-host-1123-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ the\\ daemon\\ listens\\ on\\ the\\ port\\ stored\\ in\\ daemon\\.toml'
REPORT = 'docs/plans/shared-host-1123-a-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/src/listen.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/src/identity.rs',
    'crates/ralphy-cli/src/daemon.rs',
    'crates/ralphy-cli/src/daemon/locate.rs',
    'crates/ralphy-cli/src/cli/tests/daemon_cmd.rs',
    'crates/ralphy-cli/tests/verbs/daemon_port.rs',
    'crates/ralphy-cli/tests/verbs/main.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.1': 'store_port_keeps_the_identity_keys', 'C2.2': 'baptize_keeps_the_stored_port', 'C2.3': 'a_daemon_toml_with_only_a_port_has_no_identity', 'C2.8': 'the_port_range_is_7257_to_7266'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-cli --locked', expect={'C2.4': 'daemon_port_reads_the_stored_port', 'C2.5': 'two_daemons_listen_on_their_stored_ports', 'C2.6': 'the_port_flag_wins_over_the_stored_port', 'C2.7': 'a_taken_stored_port_stops_the_daemon', 'C2.9': 'a_taken_stored_port_names_the_daemon_that_holds_it'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
