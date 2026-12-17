#!/usr/bin/env python3
"""Stage 1 of idle-consoles-789-a: the Windows job spike, measured and recorded."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)

REPORT = "docs/plans/idle-consoles-789-a-stage-1-report.md"
NOTE = "docs/research/console-job-spike-2026-12.md"
ADR88 = "docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md"
SUBJECT = r"^docs\(research\): measure the two Windows means of putting a console in a job$"
PY = Path(sys.executable).as_posix()
# Five `### Point <k>` headings, each followed by a `Launcher:` line before the next heading.
NOTE_HAS_FIVE_LAUNCHER_POINTS = (
    f'"{PY}" -c "import sys; t = open(\'{NOTE}\', encoding=\'utf-8\').read().split(\'### Point \')[1:]; '
    "n = len({p[0] for p in t if p[:1] in '12345' and 'Launcher:' in p}); print(n); sys.exit(n < 5)\""
)

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched([NOTE, ADR88, REPORT], subject=SUBJECT)  # C1.5
V.run_proof(NOTE_HAS_FIVE_LAUNCHER_POINTS, expect=[], check="C1.1")
V.assert_grep_nonzero(r"1[ ,]?000 (short )?children", [NOTE])  # C1.2
V.assert_grep_nonzero(r"^## Amendment \d{4}-\d{2}-\d{2} — D3, decided", [ADR88])  # C1.3
V.assert_grep_nonzero(r"^Status: proposed$", [ADR88])  # C1.4
V.run_proof(f"npx -y markdownlint-cli2@0.24.2 {NOTE} {ADR88}", expect=[], check="C1.6", timeout=600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
