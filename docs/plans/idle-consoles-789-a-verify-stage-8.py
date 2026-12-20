#!/usr/bin/env python3
"""Stage 8 of idle-consoles-789-a: the observe-only console survey; ADR-0088 accepted."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-a-stage-8-report.md"
ADR88 = 'docs/adr/0088-the-daemon-keeps-a-process-registry-per-console.md'

V.assert_clean_tree()
SUBJECT_0 = "^feat: the console survey records each console's processes and memory$"
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/process_registry/observers.rs',
        'crates/ralphy-daemon/src/process_registry/observers/survey.rs',
        'crates/ralphy-daemon/src/routes/ws_command.rs',
        'crates/ralphy-daemon/src/routes/ws_command/survey_verbs.rs',
        'crates/ralphy-cli/src/console.rs',
        'crates/ralphy-cli/src/console/survey.rs',
        ADR88,
        'docs/ARCHITECTURE.md',
        'changelog.d/789-process-registry.md',
        'assets/wording/daemon.json',
        'crates/ralphy-daemon/src/dispatch/argv.rs',
        'crates/ralphy-daemon/src/dispatch/tests.rs',
        'crates/ralphy-daemon/src/dispatch/verb.rs',
        'crates/ralphy-daemon/src/dispatch/verb/all.rs',
        'crates/ralphy-daemon/src/dispatch/verb/class.rs',
        'crates/ralphy-daemon/src/process_registry.rs',
        'crates/ralphy-daemon/src/routes.rs',
        'crates/ralphy-daemon/src/session/manager.rs',
        'crates/ralphy-daemon/src/wording.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon -p ralphy-cli --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-cli -p ralphy-daemon --no-fail-fast -E "(package(ralphy-cli) & (test(/the_survey_verbs_are_refused_inside_a_console$/) | test(/the_survey_summary_of_a_fixture$/))) | (package(ralphy-daemon) & (test(/the_survey_holds_an_observer_while_on$/) | test(/a_survey_line_has_its_keys$/) | test(/old_survey_files_are_deleted$/) | test(/the_survey_verb_wants_a_boolean$/)))"',
    expect={
        'C8.1': 'the_survey_holds_an_observer_while_on',
        'C8.2': 'a_survey_line_has_its_keys',
        'C8.3': 'old_survey_files_are_deleted',
        'C8.4': 'the_survey_verbs_are_refused_inside_a_console',
        'C8.5': 'the_survey_verb_wants_a_boolean',
        'C8.6': 'the_survey_summary_of_a_fixture',
    },
    timeout=3600,
)
V.assert_grep_nonzero(r"^Status: accepted$", [ADR88])  # C8.7
V.run_proof("cargo run -q -p xtask -- changelog --check", expect=[], check="C8.8", timeout=1800)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
