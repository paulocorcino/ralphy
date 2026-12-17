#!/usr/bin/env python3
"""Stage 1 of idle-consoles-789-p: ADR-0083 facts corrected, the custody amendment, three glossary terms."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)

ADR83 = "docs/adr/0083-an-idle-console-is-suspended-then-hibernated.md"
ADR88 = "docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md"
REPORT = "docs/plans/idle-consoles-789-p-stage-1-report.md"
SUBJECT = r"^docs\(adr\): correct ADR-0083 facts and add the custody, start queue and survey terms$"

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched([ADR83, ADR88, "CONTEXT.md", REPORT], subject=SUBJECT)
V.run_gate(f"typos {ADR83} {ADR88} CONTEXT.md", timeout=300)

V.assert_grep_zero(r"chosen \(`create-chat`\)|`create-chat` returns a new id", [ADR83])  # C1.1
V.assert_grep_zero(r"session/manager\.rs:1[23][15]|session/screen\.rs:221", [ADR83])  # C1.2
V.assert_grep_nonzero(
    r"^## Amendment \d{4}-\d{2}-\d{2} — the custody record keeps the root in every mode$", [ADR83]
)  # C1.3
V.run_proof(
    "git grep -c -e \"^Status: proposed$\" -- docs/adr/0083-*.md docs/adr/0088-*.md",
    expect=[f"{ADR83}:1", f"{ADR88}:1"],
    check="C1.4",
)
V.assert_grep_nonzero(r"^\*\*Custody record\*\*:", ["CONTEXT.md"])  # C1.5
V.assert_grep_nonzero(r"^\*\*Start queue\*\*:", ["CONTEXT.md"])  # C1.6
V.assert_grep_nonzero(r"^\*\*Console survey\*\*:", ["CONTEXT.md"])  # C1.7
V.run_proof(
    f"npx -y markdownlint-cli2@0.24.2 {ADR83} {ADR88} CONTEXT.md", expect=[], check="C1.8", timeout=600
)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
