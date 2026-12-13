#!/usr/bin/env python3
"""Stage 2 of cloud-storage-1324-c: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ade\\):\\ send\\ vaults\\ after\\ each\\ change,\\ with\\ one\\ switch'
REPORT = 'docs/plans/cloud-storage-1324-c-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-cloud-storage.ts',
    'crates/ralphy-daemon/assets/ui/wb-cloud-storage.part.html',
    'crates/ralphy-daemon/assets/ui/wb-vault-cloud.ts',
    'crates/ralphy-daemon/assets/ui/wb-vault-dialog.part.html',
    'crates/ralphy-daemon/assets/ui/wb-attention-kinds.ts',
    'crates/ralphy-daemon/ui-tests/wb-cloud-storage.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-vault-cloud.test.mjs',
    'crates/ralphy-daemon/ui-tests/wb-attention-cloud.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'changelog.d/1328.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'the vault space switch turns sending on', 'C2.2': 'the vault modal excludes its checkout from sending', 'C2.3': 'the attention list shows a failed send and a full drive'}, timeout=5400)
V.run_gate('cargo run -q -p xtask -- changelog --check', timeout=5400, gate='C2.4', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
