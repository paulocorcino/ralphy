#!/usr/bin/env python3
"""End-to-end of epics-1271-1220-1116-1232-t1: residue greps and the release size (D11)."""
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from _verify import V  # noqa: E402

TREE = Path(__file__).resolve().parents[2]
os.chdir(TREE)
LIMIT = 2_000_000
NAME = 'ralphy.exe' if os.name == 'nt' else 'ralphy'

V.assert_grep_zero(r'RALPHY_SPIKE', ['crates/'])
V.assert_grep_zero(r'ralphy-tray', ['crates/ralphy-daemon/Cargo.toml'])


def build(tree: Path) -> int:
    ok = V.run_gate('cargo build --release --locked --bin ralphy', cwd=str(tree), timeout=5400)
    exe = tree / 'target' / 'release' / NAME
    return exe.stat().st_size if ok and exe.is_file() else -1


base_sha = subprocess.run(['git', 'merge-base', 'HEAD', 'main'], capture_output=True, text=True).stdout.strip()
common = subprocess.run(['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'],
                        capture_output=True, text=True).stdout.strip()
scratch = Path(common).parent / '.claude' / 'worktrees' / 'epics-1271-1220-1116-1232-t1-size-base'
subprocess.run(['git', 'worktree', 'add', '--detach', str(scratch), base_sha], check=True)
try:
    os.environ.pop('CARGO_TARGET_DIR', None)
    base = build(scratch)
    head = build(TREE)
finally:
    subprocess.run(['git', 'worktree', 'remove', '--force', str(scratch)], check=False)
grew = head - base
V._record(f'release binary grew by {grew} bytes (limit {LIMIT})', base > 0 and head > 0 and grew <= LIMIT)
sys.exit(V.summarize())
