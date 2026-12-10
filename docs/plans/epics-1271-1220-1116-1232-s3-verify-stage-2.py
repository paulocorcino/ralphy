#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-s3: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
SUBJECT = '^feat\\(ade\\):\\ the\\ setup\\ ends\\ with\\ a\\ first\\ agent\\ console\\ open'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-s3-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-setup-agent.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup.ts',
    'crates/ralphy-daemon/assets/ui/wb-setup.part.html',
    'crates/ralphy-daemon/ui-tests/wb-setup-agent.test.mjs',
    'crates/ralphy-daemon/ui-tests/index.mjs',
    'tests/browser/setup/wb_setup_steps.py',
    'changelog.d/1224.md',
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
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'the agent step lists only the available agents', 'C2.2': 'with no agent the step shows the roster reasons and the doctor command', 'C2.3': 'finishing posts require login only when the box is checked', 'C2.4': 'finishing opens the project and the chosen agent console'}, timeout=5400)
V.run_proofs('python tests/browser/setup/wb_setup_steps.py', expect={'C2.5': 'the three steps end in the workbench'}, timeout=5400)
V.assert_file_exists('changelog.d/1224.md')
V.run_proof('cargo run -q -p xtask -- changelog --check', expect=[], check='C2.6')
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
