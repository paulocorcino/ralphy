#!/usr/bin/env python3
"""Stage 1 of epics-1271-1220-1116-1232-s3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ the\\ setup\\ asks\\ for\\ the\\ login\\ factors\\ and\\ a\\ first\\ project'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s3-stage-1-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-qr.ts',
    'crates/ralphy-daemon/assets/ui/wb-security-dialog.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup-security.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup-project.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup.part.html',
    'crates/ralphy-daemon/ui-tests/wb-setup-steps.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C1.1': 'the setup starts at the first step not done', 'C1.2': 'the project step is skipped when a project exists', 'C1.3': 'require login is off by default', 'C1.4': 'skipping both factors records the security step as skipped', 'C1.6': 'the password is set before the authenticator'}, timeout=5400)
grep('C1.5', 'token/remint|daemon-token|access token', ['crates/ralphy-daemon/assets/ui/wb-setup*'], want=False)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
