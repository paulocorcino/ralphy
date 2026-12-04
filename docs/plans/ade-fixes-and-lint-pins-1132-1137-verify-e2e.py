"""Run the complete final gate and require all eight stage reports."""
import os
from pathlib import Path
import sys
from _verify import V

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
V.assert_no_placeholders("docs/plans/ade-fixes-and-lint-pins-1132-1137.md")
V.run_gate("cargo run -q -p xtask -- gate", cwd=str(ROOT), timeout=3600,
           slug="ade-fixes-and-lint-pins-1132-1137", gate="full")
for stage in range(1, 9):
    V.assert_report_exists(f"docs/plans/ade-fixes-and-lint-pins-1132-1137-stage-{stage}-report.md")
V.assert_clean_tree()
sys.exit(V.summarize())
