#!/usr/bin/env python3
"""Stage 8 of idle-consoles-789-b: a saved screen under a grey veil, and the Starting hint."""
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from _verify import V  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
# A parent session may point CARGO_TARGET_DIR at another worktree's target.
os.environ.pop("CARGO_TARGET_DIR", None)

REPORT = "docs/plans/idle-consoles-789-b-stage-8-report.md"

V.assert_clean_tree()
SUBJECT_0 = '^feat\\(ade\\): a console comes back as its last screen under a veil$'
V.assert_commit_present(SUBJECT_0)
V.assert_only_files_touched(
    [
        'docs/DESIGN-SYSTEM.md',
        'docs/design-system/console-veil.md',
        'crates/ralphy-daemon/assets/ui/styles/06-consoles.css',
        'crates/ralphy-daemon/src/routes/api_sessions.rs',
        'crates/ralphy-daemon/assets/ui/wb-api.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-placeholder.ts',
        'crates/ralphy-daemon/ui-tests/wb-console-veil.test.mjs',
        'crates/ralphy-daemon/ui-tests/index.mjs',
        'docs/ARCHITECTURE.md',
        'changelog.d/789-console-start.md',
        'crates/ralphy-daemon/assets/ui/wb-console-veil.ts',
        'crates/ralphy-daemon/assets/ui/wb-console-spawn.ts',
        'crates/ralphy-daemon/src/session/manager/custody.rs',
        'crates/ralphy-daemon/src/session/screen.rs',
        'crates/ralphy-daemon/src/tests/families.rs',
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
    'cargo nextest run --locked -p ralphy-daemon --no-fail-fast -E "(package(ralphy-daemon) & (test(/the_screen_route_returns_the_saved_text$/) | test(/the_screen_route_answers_404_without_a_screen$/)))"',
    expect={
        'C8.1': 'the_screen_route_returns_the_saved_text',
        'C8.2': 'the_screen_route_answers_404_without_a_screen',
    },
    timeout=3600,
)
V.run_gate("cargo run -q -p xtask -- oversized --check", timeout=1800)
UI_VEIL_TEST = 'node --test crates/ralphy-daemon/ui-tests/wb-console-veil.test.mjs'
V.run_proof(UI_VEIL_TEST, expect=['the placeholder shows the saved screen under the veil'], check="C8.3", timeout=900)
V.run_proof(UI_VEIL_TEST, expect=["a click shows starting until the session opens"], check="C8.4", timeout=900)
V.assert_grep_nonzero(r"console-veil\.md", ["docs/DESIGN-SYSTEM.md"])  # C8.5
V.run_proof("cargo run -q -p xtask -- changelog --check", expect=[], check="C8.6", timeout=1800)
V.assert_report_exists(REPORT)
sys.exit(V.summarize())
