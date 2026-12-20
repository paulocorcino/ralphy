#!/usr/bin/env python3
"""Stage 7 of idle-consoles-789-a: ralphy console list, show and processes, and the doctor line."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-7-report.md"
CONSOLE_RS = 'crates/ralphy-cli/src/console.rs'
CLI_RS = 'crates/ralphy-cli/src/cli.rs'

V.assert_clean_tree()
SUBJECT_0 = "^feat\\(cli\\): ralphy console lists each console's processes$"
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/routes/api_consoles.rs',
        'crates/ralphy-daemon/src/routes.rs',
        CLI_RS,
        CONSOLE_RS,
        'crates/ralphy-cli/src/console/format.rs',
        'crates/ralphy-cli/src/doctor.rs',
        'crates/ralphy-cli/src/doctor/probe.rs',
        'crates/ralphy-cli/src/doctor/tests.rs',
        'crates/ralphy-cli/src/doctor/tests_container_mode.rs',
        'crates/ralphy-cli/src/main.rs',
        'crates/ralphy-daemon/src/process_registry.rs',
        'crates/ralphy-daemon/src/session/manager.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon -p ralphy-cli --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-cli -p ralphy-daemon --no-fail-fast -E "(package(ralphy-cli) & (test(/the_console_list_table_shows_memory_in_mb$/) | test(/an_unknown_console_exits_two$/) | test(/doctor_names_the_container_mode$/))) | (package(ralphy-daemon) & (test(/api_consoles_lists_the_mode_and_each_console$/) | test(/api_consoles_gives_the_rows_of_one_console$/)))"',
    expect={
        'C7.1': 'api_consoles_lists_the_mode_and_each_console',
        'C7.2': 'api_consoles_gives_the_rows_of_one_console',
        'C7.3': 'the_console_list_table_shows_memory_in_mb',
        'C7.4': 'an_unknown_console_exits_two',
        'C7.5': 'doctor_names_the_container_mode',
    },
    timeout=3600,
)
V.assert_grep_zero(r"ADR-\d{4}", [CONSOLE_RS, 'crates/ralphy-cli/src/console/format.rs'])  # C7.6
# C7.6: cli.rs cited ADRs in `//` comments before this stage, so the help text itself is read.
V.run_gate(
    f'"{sys.executable}" -c "import subprocess,re,sys; o=subprocess.run(['
    "'cargo','run','-q','--locked','-p','ralphy-cli','--bin','ralphy','--','console','--help'],"
    'capture_output=True,text=True); t=o.stdout+o.stderr; print(t); '
    "sys.exit(o.returncode!=0 or bool(re.search(r'ADR-[0-9]{4}',t)))\"",
    timeout=1800,
)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
