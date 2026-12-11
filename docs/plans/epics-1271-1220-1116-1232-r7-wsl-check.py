#!/usr/bin/env python3
"""C1.4 of epics-1271-1220-1116-1232-r7: run the ignored WSL test of the slow-disk watcher.

Runs from Windows. It translates this tree's path for WSL, then runs, inside WSL Ubuntu-22.04, only the ignored test
`a_windows_write_under_mnt_c_gives_tree_dirty_within_the_poll_period` of `ralphy-daemon`, built in a WSL-side target
dir so it never shares the Windows target. Exit 0 only when nextest reports that one test as passed.
"""
import subprocess
import sys
from pathlib import Path

DISTRO = "Ubuntu-22.04"
TEST = "a_windows_write_under_mnt_c_gives_tree_dirty_within_the_poll_period"
TREE = Path(__file__).resolve().parents[2]


def wsl(*args: str, timeout: int) -> subprocess.CompletedProcess:
    return subprocess.run(["wsl.exe", "-d", DISTRO, "--", *args], capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=timeout)


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    if sys.platform != "win32":
        print("this check runs from Windows: it needs a Windows write under /mnt/c")
        return 1
    found = wsl("wslpath", "-a", TREE.as_posix(), timeout=60)
    if found.returncode != 0 or not found.stdout.strip().startswith("/mnt/"):
        print(f"wslpath failed: {found.stderr.strip() or found.stdout.strip()}")
        return 1
    tree = found.stdout.strip()
    script = (
        f"cd '{tree}' && export CARGO_TARGET_DIR=\"$HOME/ralphy-target-wsl\" && "
        f"cargo nextest run -p ralphy-daemon --locked --run-ignored only -E 'test({TEST})'"
    )
    run = wsl("bash", "-lc", script, timeout=5400)
    print(run.stdout[-6000:])
    print(run.stderr[-6000:])
    passed = run.returncode == 0 and TEST in run.stdout + run.stderr and "PASS" in run.stdout + run.stderr
    print("C1.4", "pass" if passed else "FAIL")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
