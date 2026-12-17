#!/usr/bin/env python3
"""Stage 2 of idle-consoles-789-p: attach and watch move out of the session table."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
os.environ.pop("CARGO_TARGET_DIR", None)

MANAGER = "crates/ralphy-daemon/src/session/manager.rs"
ATTACH = "crates/ralphy-daemon/src/session/manager/attach.rs"
FRAGMENT = "changelog.d/789-idle-consoles-prep.md"
REPORT = "docs/plans/idle-consoles-789-p-stage-2-report.md"
SUBJECT = r"^refactor\(daemon\): move attach and watch out of the session table$"
PY = Path(sys.executable).as_posix()
LINES_MANAGER_AT_MOST_400 = (
    f'"{PY}" -c "import sys; n = sum(1 for _ in open(\'{MANAGER}\', encoding=\'utf-8\')); '
    'print(n); sys.exit(n > 400)"'
)

V.assert_clean_tree()
V.assert_commit_present(SUBJECT)
V.assert_only_files_touched([MANAGER, ATTACH, FRAGMENT, REPORT], subject=SUBJECT)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)

V.run_proof(LINES_MANAGER_AT_MOST_400, expect=[], check="C2.1")
V.run_proof(
    'cargo nextest run -p ralphy-daemon --locked -E "test(/session::manager::/)"',
    expect=["PASS"],
    check="C2.2",
    timeout=3600,
)
V.assert_grep_nonzero(r"REGISTRATION INVARIANT", [ATTACH])  # C2.3
V.run_proof("cargo run -q -p xtask -- oversized --check", expect=[], check="C2.4", timeout=1800)
V.run_proof("cargo run -q -p xtask -- changelog --check", expect=[], check="C2.5", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
