#!/usr/bin/env python3
"""Stage 3 of resources-1449-e: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ the\\ attention\\ rows\\ of\\ short\\ memory\\ and\\ a\\ nearly\\ full\\ disk\\ \\(\\#1454\\)'
REPORT = 'docs/plans/resources-1449-e-stage-3-report.md'
FILES = ['crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts', 'crates/ralphy-daemon/assets/ui/wb-attention.ts', 'crates/ralphy-daemon/assets/ui/globals.d.ts', 'crates/ralphy-daemon/assets/ui/wb-machine-meter.ts', 'crates/ralphy-daemon/ui-tests/wb-attention-machine.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs']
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'machine rows name short memory and a full disk', 'C3.2': 'a peer machine row opens that machine', 'C3.3': 'a local machine request opens this machine', 'C3.4': 'a machine request row has no Dismiss', 'C3.5': 'machine-open opens the load summary of that machine'}, timeout=5400)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
