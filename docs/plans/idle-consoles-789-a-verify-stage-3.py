#!/usr/bin/env python3
"""Stage 3 of idle-consoles-789-a: the cgroup leaf and the process-group container."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-3-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(proc-util\\): the cgroup leaf and the process-group container$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-proc-util/src/container.rs',
        'crates/ralphy-proc-util/src/container/cgroup.rs',
        'crates/ralphy-proc-util/src/container/group.rs',
        'crates/ralphy-proc-util/src/container/stat.rs',
        'crates/ralphy-proc-util/src/container/facts.rs',
        'crates/ralphy-proc-util/tests/fixtures/proc_stat_plain.txt',
        'crates/ralphy-proc-util/tests/fixtures/proc_stat_paren.txt',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-proc-util --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-proc-util --no-fail-fast -E "(package(ralphy-proc-util) & (test(/the_cgroup_steps_run_in_the_fixed_order$/) | test(/prepare_writes_the_pid_then_the_controllers$/) | test(/a_leaf_reads_cpu_and_memory_from_its_files$/) | test(/a_missing_cgroup_file_reads_as_unknown$/) | test(/a_failed_cgroup_step_names_its_file$/) | test(/ending_a_leaf_writes_cgroup_kill$/) | test(/the_stat_parser_reads_a_comm_with_a_parenthesis$/) | test(/unit_dir_follows_the_self_cgroup_line$/)))"',
    expect={
        'C3.1': 'the_cgroup_steps_run_in_the_fixed_order',
        'C3.2': 'prepare_writes_the_pid_then_the_controllers',
        'C3.3': 'a_leaf_reads_cpu_and_memory_from_its_files',
        'C3.4': 'a_missing_cgroup_file_reads_as_unknown',
        'C3.5': 'a_failed_cgroup_step_names_its_file',
        'C3.6': 'ending_a_leaf_writes_cgroup_kill',
        'C3.7': 'the_stat_parser_reads_a_comm_with_a_parenthesis',
        'C3.8': 'unit_dir_follows_the_self_cgroup_line',
    },
    timeout=3600,
)
CLIPPY_LINUX = 'cargo clippy --locked --target x86_64-unknown-linux-gnu -p ralphy-proc-util --all-targets -- -D warnings'
V.run_gate(CLIPPY_LINUX, gate="C3.9-linux-clippy", timeout=3600)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
