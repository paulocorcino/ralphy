"""Run a stage's checks before commit, or audit its complete committed range."""
import argparse
import fnmatch
import os
from pathlib import Path
import subprocess
import sys
from _verify import V

STAGE = 6
SLUG = 'ade-fixes-and-lint-pins-1132-1137'
ALLOWED = ['docs/adr/0036-workbench-daemon-integration-protocol.md', 'docs/ARCHITECTURE.md', 'crates/ralphy-daemon/src/routes/presence.rs', 'crates/ralphy-daemon/src/routes/presence/tests.rs', 'crates/ralphy-daemon/src/routes/presence/repo_stamps.rs', 'crates/ralphy-daemon/assets/ui/wb-console-feeds.ts', 'crates/ralphy-daemon/assets/ui/wb-projects-store.ts', 'crates/ralphy-daemon/assets/ui/wb-projects-fleet.ts', 'crates/ralphy-daemon/assets/ui/wb-projects-rekey.ts', 'crates/ralphy-daemon/assets/ui/wb-console-session.ts', 'crates/ralphy-daemon/ui-tests/wb-console-feeds.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-projects-store.test.mjs', 'crates/ralphy-daemon/ui-tests/wb-projects-rekey.test.mjs', 'crates/ralphy-daemon/ui-tests/index.mjs', 'crates/ralphy-daemon/tests/repos_rekey.rs', 'tests/browser/console/wb_project_rekey.py', 'changelog.d/ade-fixes-1132-1137.md']
COMMANDS = [('focused-1', 'node --test crates/ralphy-daemon/ui-tests/wb-console-feeds.test.mjs crates/ralphy-daemon/ui-tests/wb-projects-rekey.test.mjs'), ('focused-2', 'cargo nextest run --locked -p ralphy-daemon'), ('fast', 'cargo run -q -p xtask -- gate --fast'), ('windows-suite', 'cargo nextest run --workspace --locked'), ('doctests', 'cargo test --doc --workspace --locked')]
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
