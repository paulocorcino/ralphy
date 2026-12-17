#!/usr/bin/env python3
"""Stage 7 of idle-consoles-789-b: the page starts no console on load; the relaunch setting is gone."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-7-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(ade\\): the page starts no console when it loads$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'crates/ralphy-daemon/assets/ui/wb-desk-folds.ts',
        'crates/ralphy-daemon/assets/ui/wb-desk-restore.ts',
        'crates/ralphy-daemon/assets/ui/wb-settings.ts',
        'crates/ralphy-daemon/assets/ui/wb-settings-dialog.ts',
        'crates/ralphy-daemon/assets/ui/wb-client-view.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-session.ts',
        'crates/ralphy-daemon/ui-tests/wb-desk-folds.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-desk.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-client-view.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-settings-dialog.test.mjs',
        'crates/ralphy-daemon/ui-tests/wb-console-session.test.mjs',
        'crates/ralphy-daemon/src/tests/console_clicks.rs',
        'tests/browser/desk/wb_desk_303.py',
        REPORT,
    ],
    subject=SUBJECT_0,
)
V.run_gate("cargo fmt --all --check", timeout=600)
V.run_gate("cargo clippy --locked -p ralphy-daemon --all-targets --all-features -- -D warnings", timeout=3600)
V.run_gate("cargo run -q -p xtask -- complexity --check --base main", timeout=1800)
V.run_gate('npx -y jscpd@5.4.3 --baseline-from-ref main --fail-on-new-clones 0 crates', timeout=3600)
V.run_gate('node --test crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y -p typescript@7.0.2 tsc --noEmit -p crates/ralphy-daemon/assets/ui', timeout=1800)
V.run_gate('npx -y oxlint@1.97.0 --deny-warnings crates/ralphy-daemon/assets/ui crates/ralphy-daemon/ui-tests', timeout=1800)
V.run_gate('npx -y oxfmt@0.82.0 --check crates/ralphy-daemon/assets/ui/*.ts', timeout=1800)
V.run_proofs(
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/the_relaunch_setting_is_gone$/)))"',
    expect={
        'C7.4': 'the_relaunch_setting_is_gone',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
UI_FOLDS_TEST = 'node --test crates/ralphy-daemon/ui-tests/wb-desk-folds.test.mjs'
V.run_proof(UI_FOLDS_TEST, expect=['a page load starts no console'], check="C7.1", timeout=900)
V.assert_grep_zero(r"relaunch_on_load|relaunchesAgents", ["crates/ralphy-daemon/assets/ui"])  # C7.2
UI_SESSION_TEST = 'node --test crates/ralphy-daemon/ui-tests/wb-console-session.test.mjs'
V.run_proof(UI_SESSION_TEST, expect=['a returning peer starts no console by itself'], check="C7.3", timeout=900)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
