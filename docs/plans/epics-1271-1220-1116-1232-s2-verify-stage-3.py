#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-s2: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ the\\ setup\\ link\\ opens\\ the\\ setup\\ page\\ and\\ its\\ first\\ step'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s2-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-setup.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup-code.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup.part.html',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/assets/ui/globals.d.ts',
    'crates/ralphy-daemon/assets/ui/styles/11-appended.css',
    'crates/ralphy-daemon/src/tests/shell_modules.rs',
    'crates/ralphy-daemon/ui-tests/wb-setup.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/setup/wb_setup_step1.py',
    'tests/browser/setup/wb_setup_step1_address.py',
    'tests/browser/README.md',
    'changelog.d/1223.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'the setup fragment is read and removed from the address', 'C3.2': 'a page with no setup fragment trades nothing', 'C3.3': 'the setup code is posted once', 'C3.4': 'a 401 from a setup route trades the code again', 'C3.5': 'an invalid name shows its reason before Continue'}, timeout=5400)
V.run_proofs('python tests/browser/setup/wb_setup_step1.py', expect={'C3.6': 'step 1 renames the daemon'}, timeout=5400)
V.run_proofs('python tests/browser/setup/wb_setup_step1_address.py', expect={'C3.7': 'the address holds no setup code'}, timeout=5400)
V.assert_file_exists('changelog.d/1223.md')
V.run_proof('cargo run -q -p xtask -- changelog --check', expect=[], check='C3.8')
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
