#!/usr/bin/env python3
"""Stage 2 of background-tasks-1385: the Consoles view row shows the background count."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# The parent's session points CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

FEAT = r"^feat\(ade\): the console row shows how many background tasks run$"
REPORT = "docs/plans/background-tasks-1385-stage-2-report.md"
UI = "crates/ralphy-daemon/assets/ui"

V.assert_clean_tree()
V.assert_commit_present(FEAT)
V.assert_only_files_touched(
    [
        "docs/design-system/consoles-view.md",
        f"{UI}/globals-sessions.d.ts",
        f"{UI}/wb-consoles-view-state.ts",
        f"{UI}/wb-consoles-view.ts",
        f"{UI}/wb-consoles-view.part.html",
        f"{UI}/styles/02-rail-sidebar.css",
        "crates/ralphy-daemon/ui-tests/wb-consoles-view-state.test.mjs",
        REPORT,
    ],
    subject=FEAT,
)

V.run_gate(f"npx -y -p typescript@7.0.2 tsc --noEmit -p {UI}", timeout=900)
V.run_gate(f"npx -y oxlint@1.97.0 --deny-warnings {UI} crates/ralphy-daemon/ui-tests", timeout=900)
V.run_gate(
    "npx -y -p oxlint@1.97.0 -p oxlint-tsgolint@7.0.2009 oxlint --type-aware --deny-warnings"
    f" --report-unused-disable-directives-severity=error {UI}",
    timeout=900,
)
V.run_gate(f"npx -y oxfmt@0.82.0 --check {UI}/*.ts", timeout=900)
V.run_gate(f"npx -y html-validate@11.27.0 {UI}", timeout=900)
V.run_gate(f'npx -y stylelint@18.2.0 "{UI}/styles/*.css"', timeout=900)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)

V.run_proofs(
    "node --test crates/ralphy-daemon/ui-tests",
    expect={
        "C2.1": "a working row with background tasks shows their count",
        "C2.2": "a working row with no background task shows no count",
        "C2.3": "only a working row shows the count",
    },
    timeout=1800,
)
V.assert_grep_nonzero(r'x-text="r\.count"', [f"{UI}/wb-consoles-view.part.html"])  # C2.4
V.assert_grep_nonzero(r"console-row-count", ["docs/design-system/consoles-view.md"])  # C2.5
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
