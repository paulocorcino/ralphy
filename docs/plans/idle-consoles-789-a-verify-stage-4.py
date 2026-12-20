#!/usr/bin/env python3
"""Stage 4 of idle-consoles-789-a: each console starts inside its container and ends with it."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-4-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^refactor\\(pty\\): move the batch rules to their own module$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-pty/src/lib.rs',
        'crates/ralphy-pty/src/batch.rs',
    ],
    subject=SUBJECT_0,
)
SUBJECT_1 = '^feat\\(daemon\\): each console starts inside its container and ends with it$'
V.assert_commit_present(SUBJECT_1)
V.assert_only_files_touched(
    [
        'crates/ralphy-pty/src/lib.rs',
        'crates/ralphy-pty/src/batch.rs',
        'crates/ralphy-cli/src/cli.rs',
        'crates/ralphy-cli/src/console_launcher.rs',
        'crates/ralphy-cli/src/daemon.rs',
        'crates/ralphy-cli/src/bin/console_tree_test_child.rs',
        'crates/ralphy-cli/tests/console_container.rs',
        'crates/ralphy-daemon/src/lib.rs',
        'crates/ralphy-daemon/src/routes.rs',
        'crates/ralphy-daemon/src/session/containers.rs',
        'crates/ralphy-daemon/src/session.rs',
        'crates/ralphy-daemon/src/session/manager.rs',
        'crates/ralphy-daemon/src/autostart.rs',
        'crates/ralphy-daemon/src/autostart/tests.rs',
        'crates/ralphy-cli/src/main.rs',
        'crates/ralphy-daemon/src/serve.rs',
        REPORT,
    ],
    subject=SUBJECT_1,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-pty -p ralphy-cli -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-cli -p ralphy-daemon -p ralphy-pty --no-fail-fast -E "(package(ralphy-cli) & (test(/closing_a_console_ends_its_whole_tree$/) | test(/the_launcher_waits_for_the_assignment$/) | test(/a_failed_assignment_starts_nothing$/) | test(/ctrl_c_reaches_the_agent_and_the_console_lives$/) | test(/a_console_child_sees_its_console_id$/) | test(/the_launcher_enters_its_cgroup_leaf$/))) | (package(ralphy-daemon) & (test(/systemd_unit_delegates_its_cgroup$/))) | (package(ralphy-pty) & (test(/a_wrapped_batch_command_is_refused_on_its_inner_line$/) | test(/batch_refusal_table$/)))"',
    expect={
        'C4.1': 'closing_a_console_ends_its_whole_tree',
        'C4.2': 'the_launcher_waits_for_the_assignment',
        'C4.3': 'a_failed_assignment_starts_nothing',
        'C4.4': 'ctrl_c_reaches_the_agent_and_the_console_lives',
        'C4.5': 'a_console_child_sees_its_console_id',
        'C4.6': 'a_wrapped_batch_command_is_refused_on_its_inner_line',
        'C4.7': 'the_launcher_enters_its_cgroup_leaf',
        'C4.8': 'systemd_unit_delegates_its_cgroup',
        'C4.9': 'batch_refusal_table',
    },
    timeout=3600,
)
V.run_proof("cargo run -q -p xtask -- oversized --check", expect=[], check="C4.10", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
