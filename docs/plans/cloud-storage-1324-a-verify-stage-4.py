#!/usr/bin/env python3
"""Stage 4 of cloud-storage-1324-a: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ Send\\ now\\ and\\ the\\ cloud\\ state\\ in\\ the\\ vault\\ modal'
REPORT = 'docs/plans/cloud-storage-1324-a-stage-4-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/wb-vault-store.ts',
    'crates/ralphy-daemon/assets/ui/wb-app.ts',
    'crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'docs/DESIGN-SYSTEM.md',
    'changelog.d/1326.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C4.1': 'the vault modal hides the cloud row without a provider', 'C4.2': 'the vault modal shows when the vault was sent', 'C4.3': 'send now sends the vault and shows it is pending', 'C4.4': 'the vault modal shows a failed send with its reason'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C4.5', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
