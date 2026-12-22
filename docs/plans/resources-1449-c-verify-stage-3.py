#!/usr/bin/env python3
"""Stage 3 of resources-1449-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(daemon\\):\\ the\\ machine\\ socket\\ channel\\ sends\\ the\\ meter\\ of\\ this\\ daemon\\ \\(\\#1452\\)'
REPORT = 'docs/plans/resources-1449-c-stage-3-report.md'
FILES = ['crates/ralphy-daemon/src/mux/kinds.rs', 'crates/ralphy-daemon/src/mux/kinds/machine.rs', 'crates/ralphy-daemon/src/routes/presence.rs', 'crates/ralphy-daemon/src/routes/shared.rs', 'crates/ralphy-daemon/src/routes.rs', 'crates/ralphy-daemon/src/mux/socket/tests.rs', 'crates/ralphy-daemon/tests/mux/machine.rs', 'crates/ralphy-daemon/tests/mux/main.rs', 'crates/ralphy-daemon/ui-tests/fixtures/machine-meter.json', 'crates/xtask/tests/ui_contract/shared_replies.rs', 'crates/ralphy-daemon/ui-tests/shared-replies.test.mjs']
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
V.run_proofs('cargo nextest run -p ralphy-daemon --locked --retries 2', expect={'C3.1': 'a_meter_channel_gets_the_local_entry_at_once', 'C3.2': 'a_machine_open_with_an_unknown_level_is_refused', 'C3.3': 'the_meter_frame_keeps_its_shape', 'C3.4': 'every_kind_is_read_from_its_name', 'C3.5': 'a_meter_channel_gets_a_frame_per_reading'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
