#!/usr/bin/env python3
"""Stage 2 of epics-1271-1220-1116-1232-r5: scope, stage gates and proofs. Run it from the phase tree's root."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
os.environ['CARGO_TARGET_DIR'] = str(TREE / 'target')
SUBJECT = '^feat\\(ui\\):\\ load\\ the\\ diagram\\ library\\ and\\ the\\ note\\ editor\\ on\\ first\\ use'
REPORT = 'docs/plans/epics-1271-1220-1116-1232-r5-stage-2-report.md'
FILES = [
    'crates/ralphy-daemon/assets/ui/wb-vendor-load.ts',
    'crates/ralphy-daemon/assets/ui/index.html',
    'crates/ralphy-daemon/assets/ui/wb-viewer-render.ts',
    'crates/ralphy-daemon/assets/ui/wb-viewer-markdown.ts',
    'crates/ralphy-daemon/assets/ui/wb-dbml-draw.ts',
    'crates/ralphy-daemon/assets/ui/wb-notes-editor.ts',
    'crates/ralphy-daemon/src/tests/served_vendor.rs',
    'crates/ralphy-daemon/ui-tests/wb-viewers.test.mjs',
    'tests/browser/files/wb_lazy_vendor_1263.py',
]
GLOBS = []


def touched_by_globs() -> list:
    out = os.popen('git log -50 --name-only --format=').read().split()
    return sorted({f for f in out for g in GLOBS if Path(f).match(g)})


V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched(FILES + touched_by_globs() + [REPORT], subject=SUBJECT)
V.run_gate('cargo run -q -p xtask -- gate --fast', timeout=5400)
V.run_proofs('node --test --test-reporter=spec crates/ralphy-daemon/ui-tests', expect={'C2.1': 'the vendor script loader adds one script per path', 'C2.2': 'a failed vendor script load is forgotten'}, timeout=5400)
V.run_proofs('cargo nextest run -p ralphy-daemon --locked', expect={'C2.3': 'the_shell_loads_neither_the_diagram_library_nor_the_note_editor_at_start'}, timeout=5400)
V.run_gate('python tests/browser/files/wb_lazy_vendor_1263.py', timeout=5400, gate='C2.4', _proof=True)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
