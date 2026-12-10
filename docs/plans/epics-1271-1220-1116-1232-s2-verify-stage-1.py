#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-s2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(daemon\\):\\ the\\ daemon\\ identity\\ can\\ change\\ while\\ the\\ daemon\\ runs'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s2-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/src/identity.rs',
    'crates/ralphy-daemon/src/identity/live.rs',
    'crates/ralphy-daemon/src/lib.rs',
    'crates/ralphy-daemon/src/routes.rs',
    'crates/ralphy-daemon/src/serve.rs',
    'crates/ralphy-daemon/src/serve/peers.rs',
    'crates/ralphy-daemon/src/routes/api_fleet.rs',
    'crates/ralphy-daemon/src/routes/api_neighbor.rs',
    'crates/ralphy-daemon/src/routes/api_peer.rs',
    'crates/ralphy-daemon/src/routes/api_read.rs',
    'crates/ralphy-daemon/src/routes/api_security.rs',
    'crates/ralphy-daemon/src/routes/api_sessions.rs',
    'crates/ralphy-daemon/src/routes/api_telegram.rs',
    'crates/ralphy-daemon/src/routes/presence.rs',
    'crates/ralphy-daemon/src/routes/ws_session.rs',
    'crates/ralphy-daemon/src/routes/ws_session/upgrade.rs',
    'crates/ralphy-daemon/src/mux/socket.rs',
    'crates/ralphy-daemon/src/mux/socket/page.rs',
    'crates/ralphy-daemon/src/tests/live_identity.rs',
    'crates/ralphy-daemon/src/tests.rs',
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C1.1': 'a_rename_changes_the_identity_route_without_a_restart', 'C1.2': 'a_rename_changes_the_presence_beat', 'C1.3': 'a_rename_is_announced_to_the_peer_stores', 'C1.4': 'a_rename_keeps_the_daemon_id_on_disk'}, timeout=5400)
grep('C1.5', 'pub fn router\\(\\s*identity: Option<identity::Identity>', ['crates/ralphy-daemon/src/lib.rs'], want=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
