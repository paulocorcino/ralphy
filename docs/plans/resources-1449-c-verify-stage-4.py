#!/usr/bin/env python3
"""Stage 4 of resources-1449-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ header\\ meter\\ and\\ the\\ load\\ summary\\ of\\ the\\ local\\ machine\\ \\(\\#1452\\)'
REPORT = 'docs/plans/resources-1449-c-stage-4-report.md'
FILES = ['crates/ralphy-daemon/assets/ui/wb-daemon.ts', 'crates/ralphy-daemon/assets/ui/wb-daemon-spawn.ts', 'crates/ralphy-daemon/assets/ui/wb-channels.ts', 'crates/ralphy-daemon/assets/ui/wb-daemon-subscriptions.ts', 'crates/ralphy-daemon/assets/ui/wb-machine-store.ts', 'crates/ralphy-daemon/assets/ui/wb-machine-meter.ts', 'crates/ralphy-daemon/assets/ui/wb-machine-meter.part.html', 'crates/ralphy-daemon/assets/ui/wb-machine-summary.part.html', 'crates/ralphy-daemon/assets/ui/styles/14-resources.css', 'crates/ralphy-daemon/assets/ui/index.html', 'crates/ralphy-daemon/assets/ui/main.ts', 'crates/ralphy-daemon/assets/ui/wb-fleet.ts', 'crates/ralphy-daemon/assets/ui/globals.d.ts', 'crates/ralphy-daemon/ui-tests/wb-machine-meter.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs', 'crates/ralphy-daemon/ui-tests/harness-components.mjs', 'crates/ralphy-daemon/src/tests/shell_modules.rs', 'docs/DESIGN-SYSTEM.md', 'docs/design-system/machine-meter.md']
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C4.1': 'a meter frame sets the two bars and the tooltip', 'C4.2': 'a high value colors its bar', 'C4.3': 'a click on the meter opens and closes the load summary', 'C4.4': 'an unknown value shows a dash with its reason', 'C4.5': 'one meter channel per page sends its level', 'C4.6': 'the local header shows with no project and no peer'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
