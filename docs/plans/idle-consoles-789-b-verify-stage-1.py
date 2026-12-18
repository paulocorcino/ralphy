#!/usr/bin/env python3
"""Stage 1 of idle-consoles-789-b: Always on is a field of the desk record."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-1-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(desk\\): a console record keeps Always on$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/src/desk.rs',
        'crates/ralphy-daemon/src/desk/apply.rs',
        'crates/ralphy-daemon/src/desk/apply/changes.rs',
        'crates/ralphy-daemon/src/desk/apply/tests.rs',
        'crates/ralphy-daemon/assets/ui/wb-desk-sync.ts',
        'crates/ralphy-daemon/assets/ui/wb-desk-records.ts',
        'crates/ralphy-daemon/ui-tests/fixtures/api-desk--apply-cases.json',
        'crates/ralphy-daemon/assets/ui/wb-types.d.ts',
        'crates/ralphy-daemon/src/desk/tests.rs',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_gate('node --test crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y -p typescript@7.0.2 tsc --noEmit -p crates/ralphy-daemon/assets/ui', timeout=1800)
V.run_gate('npx -y oxlint@1.97.0 --deny-warnings crates/ralphy-daemon/assets/ui crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y oxfmt@0.82.0 --check crates/ralphy-daemon/assets/ui/*.ts', timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/a_desk_change_sets_always_on$/) | test(/always_on_off_is_not_written$/) | test(/every_shared_case_gives_the_desk_the_browser_expects$/)))"',
    expect={
        'C1.1': 'a_desk_change_sets_always_on',
        'C1.2': 'always_on_off_is_not_written',
        'C1.3': 'every_shared_case_gives_the_desk_the_browser_expects',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
UI_SYNC_TEST = 'node --test crates/ralphy-daemon/ui-tests/wb-desk-sync.test.mjs'
V.run_proof(UI_SYNC_TEST, expect=['every shared case gives the desk the daemon gives'], check="C1.4", timeout=900)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
