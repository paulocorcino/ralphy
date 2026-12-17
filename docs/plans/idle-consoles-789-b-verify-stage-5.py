#!/usr/bin/env python3
"""Stage 5 of idle-consoles-789-b: a clean daemon stop saves every console's screen."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-5-report.md"

V.assert_clean_tree()
SUBJECT_0 = "^feat\\(daemon\\): a clean stop saves every console's screen$"
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/session/manager/custody.rs',
        'crates/ralphy-daemon/src/serve.rs',
        'crates/ralphy-daemon/src/routes.rs',
        'crates/ralphy-daemon/src/routes/api_daemon.rs',
        'crates/ralphy-cli/src/daemon/restart.rs',
        'crates/ralphy-cli/src/daemon/stop.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon -p ralphy-cli --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-cli -p ralphy-daemon --no-fail-fast -E "(package(ralphy-cli) & (test(/stop_asks_the_daemon_before_it_kills$/))) | (package(ralphy-daemon) & (test(/save_screens_writes_each_console_screen$/) | test(/a_saved_screen_reads_back_as_its_text$/) | test(/the_stop_route_asks_for_a_clean_stop$/) | test(/forgetting_an_entry_deletes_its_screen$/)))"',
    expect={
        'C5.1': 'save_screens_writes_each_console_screen',
        'C5.2': 'a_saved_screen_reads_back_as_its_text',
        'C5.3': 'the_stop_route_asks_for_a_clean_stop',
        'C5.4': 'stop_asks_the_daemon_before_it_kills',
        'C5.5': 'forgetting_an_entry_deletes_its_screen',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
