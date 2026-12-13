#!/usr/bin/env python3
"""Stage 4 of cloud-storage-1324-b: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ Settings,\\ Cloud\\ storage,\\ connect\\ Google\\ Drive'
REPORT = 'docs/plans/cloud-storage-1324-b-stage-4-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts',
    'crates/ralphy-daemon/assets/ui/wb-cloud-storage.part.html',
    'crates/ralphy-daemon/assets/ui/wb-settings-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/cloud/wb_cloud_storage_1327.py',
    'docs/DESIGN-SYSTEM.md',
    'changelog.d/1327.md',
]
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
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C4.1': 'cloud storage shows the code and a qr code while it waits', 'C4.2': 'the copy button copies the code and opens the google page', 'C4.3': 'cloud storage shows the connected account', 'C4.4': 'an expired code offers a new code', 'C4.5': 'a peer card connects that peer', 'C4.6': 'a build without google drive says it cannot connect'}, timeout=5400)
V.run_gate('python tests/browser/cloud/wb_cloud_storage_1327.py', timeout=5400, gate='C4.7', _proof=True)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C4.8', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
