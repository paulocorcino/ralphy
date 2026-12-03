"""Run a stage's checks before commit, or audit its complete committed range."""
import argparse
import fnmatch
import os
from pathlib import Path
import subprocess
import sys
from _verify import V

STAGE = 5
SLUG = 'ade-fixes-and-lint-pins-1132-1137'
ALLOWED = ['docs/adr/0036-workbench-daemon-integration-protocol.md', 'docs/ARCHITECTURE.md', 'crates/ralphy-daemon/src/rekey.rs', 'crates/ralphy-daemon/src/rekey/tests.rs', 'crates/ralphy-daemon/src/routes/api_desk.rs', 'crates/ralphy-daemon/src/routes/api_sessions.rs', 'crates/ralphy-daemon/src/routes/api_sessions/tests.rs', 'crates/ralphy-daemon/src/routes/ws_session.rs', 'crates/ralphy-daemon/src/mux/socket/tests.rs', 'crates/ralphy-daemon/src/mux/socket/read/tests.rs', 'crates/ralphy-daemon/src/routes/ws_session/upgrade.rs', 'crates/ralphy-daemon/src/routes/ws_session/reattach.rs', 'crates/ralphy-daemon/src/routes/ws_session/tests.rs', 'crates/ralphy-daemon/src/routes/api_attention.rs', 'crates/ralphy-daemon/src/routes/api_attention/tests.rs', 'crates/ralphy-daemon/src/attention/tick.rs', 'crates/ralphy-daemon/src/attention/tick/tests.rs', 'crates/ralphy-daemon/src/routes/ws_command.rs', 'crates/ralphy-daemon/src/routes/ws_command/oneshot.rs', 'crates/ralphy-daemon/src/routes/ws_command/oneshot/collect.rs', 'crates/ralphy-daemon/src/routes/ws_command/tests.rs', 'crates/ralphy-daemon/tests/sessions/console_reattach.rs', 'crates/ralphy-daemon/src/tests/peer_session_query.rs', 'crates/ralphy-daemon/tests/command_worktree_remove.rs', 'changelog.d/ade-fixes-1132-1137.md', 'docs/plans/ade-fixes-and-lint-pins-1132-1137.md', 'docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-5.py', 'crates/ralphy-daemon/src/routes/api_peer.rs']
COMMANDS = [('focused-1', 'cargo nextest run --locked -p ralphy-daemon'), ('fast', 'cargo run -q -p xtask -- gate --fast'), ('windows-suite', 'cargo nextest run --workspace --locked'), ('doctests', 'cargo test --doc --workspace --locked')]
REPORT = f"docs/plans/{SLUG}-stage-{STAGE}-report.md"
ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--audit", metavar="START_SHA")
parser.add_argument("--head", default="HEAD", metavar="END_SHA")
args = parser.parse_args()
if not V.assert_no_placeholders(f"docs/plans/{SLUG}.md"):
    sys.exit(V.summarize())
if args.audit:
    result = subprocess.run(["git", "diff", "--name-only", args.audit, args.head],
                            capture_output=True, text=True, check=True)
    changed = result.stdout.splitlines()
    allowed = ALLOWED + [REPORT]
    # Expand the one formatter-only allowance; fnmatch may cross slashes, so compare parents too.
    def accepted(path):
        return path in allowed or any(
            "*" in item and Path(path).parent == Path(item).parent
            and fnmatch.fnmatchcase(Path(path).name, Path(item).name) for item in allowed)
    unexpected = [path for path in changed if not accepted(path)]
    print("scope:", "PASS" if not unexpected else "FAIL", unexpected)
    V.assert_report_exists(REPORT)
    V.assert_clean_tree()
    commits = subprocess.run(["git", "rev-list", "--count", f"{args.audit}..{args.head}"],
                             capture_output=True, text=True, check=True)
    present = int(commits.stdout.strip()) > 0
    print("stage commit present:", present)
    sys.exit(max(V.summarize(), int(bool(unexpected) or not present)))
for label, command in COMMANDS:
    if not V.run_gate(command, cwd=str(ROOT), timeout=3600, slug=SLUG, stage=STAGE, gate=label):
        break
sys.exit(V.summarize())
