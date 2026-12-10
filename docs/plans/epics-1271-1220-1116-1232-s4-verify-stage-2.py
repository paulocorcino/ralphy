#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-s4: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ a\\ bar\\ and\\ a\\ menu\\ item\\ lead\\ back\\ to\\ an\\ unfinished\\ setup'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s4-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-setup-bar.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup-bar.part.html',
    'crates/ralphy-daemon/assets/ui/wb-account.ts',
    'crates/ralphy-daemon/assets/ui/wb-account.part.html',
    'crates/ralphy-daemon/assets/ui/wb-connection-store.ts',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/main.ts',
    'crates/ralphy-daemon/assets/ui/wb-api.ts',
    'crates/ralphy-daemon/assets/ui/globals.d.ts',
    'crates/ralphy-daemon/src/tests/shell_modules.rs',
    'crates/ralphy-daemon/ui-tests/wb-setup-bar.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/setup/wb_setup_bar.py',
    'changelog.d/1225.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'the setup bar shows while the setup is pending on a page with no setup', 'C2.2': 'the setup bar hides once the setup is done', 'C2.3': 'finish setup opens the setup page', 'C2.4': 'dismissing finish setup posts the dismiss', 'C2.5': 'a setup push reads the setup status again'}, timeout=5400)
V.run_proofs('python tests/browser/setup/wb_setup_bar.py', expect={'C2.6': 'dismiss hides the bar on every page'}, timeout=5400)
V.assert_file_exists('changelog.d/1225.md')
V.run_proof('cargo run -q -p xtask -- changelog --check', expect=[], check='C2.7')
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
