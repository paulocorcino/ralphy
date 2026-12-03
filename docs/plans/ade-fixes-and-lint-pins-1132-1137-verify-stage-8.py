"""Run a stage's checks before commit, or audit its complete committed range."""
import argparse
import fnmatch
import os
from pathlib import Path
import subprocess
import sys
from _verify import V

STAGE = 8
SLUG = 'ade-fixes-and-lint-pins-1132-1137'
ALLOWED = ['docs/adr/0036-workbench-daemon-integration-protocol.md', 'docs/ARCHITECTURE.md', 'crates/ralphy-daemon/src/routes.rs', 'crates/ralphy-daemon/src/routes/api_sessions.rs', 'crates/ralphy-daemon/src/routes/api_sessions/tests.rs', 'crates/ralphy-daemon/src/routes/session_target.rs', 'crates/ralphy-daemon/src/routes/session_target/tests.rs', 'crates/ralphy-daemon/src/routes/ws_session.rs', 'crates/ralphy-daemon/src/routes/ws_session/upgrade.rs', 'crates/ralphy-daemon/src/routes/ws_session/upgrade/tests.rs', 'crates/ralphy-daemon/src/routes/ws_session/relay.rs', 'crates/ralphy-daemon/src/routes/ws_session/reattach.rs', 'crates/ralphy-daemon/src/routes/ws_session/tests.rs', 'crates/ralphy-daemon/tests/sessions/main.rs', 'crates/ralphy-daemon/tests/sessions/console_reattach.rs', 'crates/ralphy-daemon/tests/sessions/host_routing.rs', 'crates/ralphy-daemon/assets/ui/wb-session-route.ts', 'crates/ralphy-daemon/assets/ui/wb-console-terminal-link.ts', 'crates/ralphy-daemon/assets/ui/wb-console-terminal.ts', 'crates/ralphy-daemon/assets/ui/wb-console-spawn.ts', 'crates/ralphy-daemon/assets/ui/wb-console-dormancy.ts', 'crates/ralphy-daemon/assets/ui/wb-console-checkout.ts', 'crates/ralphy-daemon/assets/ui/wb-desk-restore.ts', 'crates/ralphy-daemon/assets/ui/wb-desk-detach.ts', 'crates/ralphy-daemon/ui-tests/wb-session-route.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-console-terminal-channel.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-console-terminal.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-console-terminal-fixture.mjs', 'crates/ralphy-daemon/ui-tests/wb-console-dormancy.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-console-checkout.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-console.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-console-desk.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-desk-restore.test.mjs', 'changelog.d/ade-fixes-1132-1137.md', 'docs/plans/ade-fixes-and-lint-pins-1132-1137.md', 'docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-stage-8.py', 'docs/plans/ade-fixes-and-lint-pins-1132-1137-verify-e2e.py', 'crates/ralphy-daemon/src/tests/peer_session_query.rs', 'crates/ralphy-daemon/src/tests/console_records.rs', 'crates/ralphy-daemon/tests/fleet_session/fleet_console.rs', 'crates/xtask/tests/ratchets/failure_free_text.rs']
COMMANDS = [('focused-ui', 'node --test crates/ralphy-daemon/ui-tests/wb-session-route.test.mjs crates/ralphy-daemon/ui-tests/wb-console-terminal-channel.test.mjs crates/ralphy-daemon/ui-tests/wb-console-dormancy.test.mjs crates/ralphy-daemon/ui-tests/wb-console-checkout.test.mjs'), ('focused-daemon', 'cargo nextest run --locked -p ralphy-daemon'), ('full', 'cargo run -q -p xtask -- gate')]
REPORT = f"docs/plans/{SLUG}-stage-{STAGE}-report.md"
ROOT = Path(__file__).resolve().parents[2]
os.chdir(ROOT)
os.environ["CARGO_TARGET_DIR"] = str(ROOT / "target-host-routing")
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
