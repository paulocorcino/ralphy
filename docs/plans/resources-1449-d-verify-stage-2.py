#!/usr/bin/env python3
"""Stage 2 of resources-1449-d: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ machine\\ meter\\ carries\\ every\\ daemon\\ of\\ the\\ local\\ fleet\\ \\(\\#1453\\)'
REPORT = 'docs/plans/resources-1449-d-stage-2-report.md'
FILES = ['crates/ralphy-daemon/src/machine/fleet.rs', 'crates/ralphy-daemon/src/machine.rs', 'crates/ralphy-daemon/src/machine/wire.rs', 'crates/ralphy-daemon/src/mux/kinds/machine.rs', 'crates/ralphy-daemon/src/routes.rs', 'crates/ralphy-daemon/src/routes/shared.rs', 'crates/ralphy-daemon/tests/mux/machine_fleet.rs', 'crates/ralphy-daemon/tests/mux/main.rs', 'crates/ralphy-daemon/ui-tests/fixtures/machine-meter--fleet.json', 'crates/ralphy-daemon/ui-tests/shared-replies.test.mjs']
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C2.1': 'the_meter_carries_the_local_daemon_and_its_peer', 'C2.2': 'an_own_meter_open_answers_the_local_entry_only', 'C2.3': 'a_stopped_peer_turns_disconnected_with_no_numbers', 'C2.4': 'a_peer_that_refuses_machine_is_unsupported', 'C2.5': 'the_fleet_meter_frame_keeps_its_shape'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
