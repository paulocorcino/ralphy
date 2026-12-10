#!/usr/bin/env python3
"""Stage 3 of epics-1271-1220-1116-1232-s6: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ on\\ a\\ shared\\ host\\ the\\ setup\\ page\\ arms\\ the\\ login\\ first'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s6-stage-3-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-setup.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup-security.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup.part.html',
    'crates/ralphy-daemon/ui-tests/wb-setup-gate.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/setup/wb_setup_gate.py',
    'changelog.d/1227.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C3.1': 'on the setup gate the security step has no skip', 'C3.2': 'on the setup gate require login is on and locked', 'C3.3': 'on the setup gate the password is set before the authenticator', 'C3.4': 'after the sign-in the setup goes on at step 3'}, timeout=5400)
V.run_proofs('python tests/browser/setup/wb_setup_gate.py', expect={'C3.5': 'the gate arms the login and the setup goes on'}, timeout=5400)
V.assert_file_exists('changelog.d/1227.md')
V.run_proof('cargo run -q -p xtask -- changelog --check', expect=[], check='C3.6')
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
