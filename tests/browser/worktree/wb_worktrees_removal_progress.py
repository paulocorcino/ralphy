"""Browser check: a removal of many ticked worktrees goes on while the
Worktrees modal is closed, shows its progress when the modal opens again, and
ends with a toast.

Fixture: a repo on `main`, registered through `ralphy daemon add`, with 12
worktrees of the operator (`git worktree add`, outside `.claude/`), so they
are on the Other tab.

Scenario 1  the daemon is listening on a free port
Scenario 2  the Other tab lists the 12 trees; Select all ticks them
Scenario 3  Remove 12 selected asks once; after the yes the modal shows
            the progress line, and dimmed rows; screenshot HERE
Scenario 4  close and open the modal again during the run: the line is
            still there, and Remove is off
Scenario 5  the end shows the toast "Removed 12 worktrees."; screenshot HERE;
            the folders are gone and the line is gone
Scenario 6  no page errors

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` and is stopped by its own
subprocess handle, never by name.

Writes .ralphy/screenshots/worktrees-removal-{progress,toast}-2026-12-15.png.
Run: python tests/browser/worktree/wb_worktrees_removal_progress.py   (exit 0 = all pass)
"""

import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import first_page  # noqa: E402

sys.stdout.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parents[3]
TARGET = REPO_ROOT / os.environ.get("RALPHY_TEST_TARGET_DIR", os.path.join("target", "debug"))
EXE = str(TARGET / ("ralphy.exe" if os.name == "nt" else "ralphy"))
SHOT_DIR = REPO_ROOT / ".ralphy" / "screenshots"
SUFFIX = "-2026-12-15" + ("" if os.name == "nt" else "-linux") + ".png"
MODAL = ".worktrees-modal"
PROGRESS = f"{MODAL} .worktrees-progress"
TREES = 12
VISIBLE_ROWS = (
    "() => [...document.querySelectorAll('.worktrees-modal .worktrees-row')]"
    "  .filter(e => e.offsetParent !== null).length"
)

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def free_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_listening(base, timeout=25):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            urllib.request.urlopen(base, timeout=1)
            return True
        except Exception:
            time.sleep(0.3)
    return False


def stop(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except Exception:
        proc.kill()


def git(cwd, *args):
    return subprocess.run(
        ["git", *args], cwd=cwd, check=True, capture_output=True, encoding="utf-8"
    ).stdout.strip()


def seed():
    """A committed repo on `main` and 12 clean worktrees of the operator."""
    root = Path(tempfile.mkdtemp(prefix="wbrm_"))
    d = root / "plain"
    d.mkdir()
    (d / "README.md").write_bytes(b"# plain\n")
    git(d, "init", "-b", "main")
    git(d, "config", "user.email", "wbrm@example.com")
    git(d, "config", "user.name", "wbrm")
    git(d, "add", "-A")
    git(d, "commit", "-m", "fixture")
    trees = [root / "trees" / f"tree-{i:02d}" for i in range(1, TREES + 1)]
    for t in trees:
        git(d, "worktree", "add", str(t), "-b", t.name)
    return d, trees


def daemon_env(daemon_dir):
    empty = tempfile.mkdtemp(prefix="wbrm_empty_")
    return dict(
        os.environ,
        RALPHY_DAEMON_DIR=daemon_dir,
        RALPHY_USAGE_DIR=empty,
        RALPHY_CLAUDE_PROJECTS_DIR=empty,
        RALPHY_CODEX_DIR=empty,
        RALPHY_OPENCODE_DB=os.path.join(empty, "none.db"),
        RALPHY_KIMI_DIR=empty,
        RALPHY_KIMI_CODE_DIR=empty,
    )


def build():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") == "1":
        return
    # The UI assets are embedded in the binary: rebuild after any assets/ui edit.
    subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)


def open_modal(page):
    page.hover("li.project .project-head")
    page.click("li.project .project-more")
    page.wait_for_selector(".project-dropdown", state="visible", timeout=5000)
    page.click(".project-dropdown .menu-item")
    page.wait_for_selector(MODAL, state="visible", timeout=5000)
    page.click(f"{MODAL} .seg-btn:has-text('Other')")


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    build()
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    env = daemon_env(tempfile.mkdtemp(prefix="wbrm_reg_"))
    repo, trees = seed()
    subprocess.run([EXE, "daemon", "add", str(repo)], env=env, check=True, capture_output=True)
    first_page.name_daemon(EXE, env)
    proc = subprocess.Popen(
        [EXE, "daemon", "--port", str(port)], env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        # --- scenario 1 ----------------------------------------------------
        if not wait_listening(base):
            check(f"daemon listening on {port}", False)
            sys.exit(1)
        check(f"daemon listening on {port}", True)

        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            thrown = []
            page.on("pageerror", lambda e: thrown.append(str(e)))
            page.goto(base)
            page.wait_for_function(
                "() => [...document.querySelectorAll('li.project')].filter(e => e.offsetParent !== null).length === 1",
                timeout=15000,
            )

            # --- scenario 2 ------------------------------------------------
            open_modal(page)
            # The Other tab lists the main checkout too.
            page.wait_for_function(f"() => ({VISIBLE_ROWS})() === {TREES + 1}", timeout=15000)
            check(f"the Other tab lists the {TREES} trees and the main checkout", True)
            page.click(f"{MODAL} .worktrees-pick-all input")
            label = page.inner_text(f"{MODAL} .worktrees-remove-picked").strip()
            check("Select all ticks them", label == f"Remove {TREES} selected", f"got={label!r}")

            # --- scenario 3 ------------------------------------------------
            page.click(f"{MODAL} .worktrees-remove-picked")
            page.wait_for_function("() => Alpine.store('modals').confirmModal.open", timeout=5000)
            page.evaluate("() => Alpine.store('modals').confirmRespond(true)")
            page.wait_for_selector(PROGRESS, state="visible", timeout=5000)
            line = page.inner_text(PROGRESS).strip()
            check("the progress line shows", line.startswith("Removing ") and f" of {TREES}" in line,
                  f"got={line!r}")
            dimmed = page.evaluate("() => document.querySelectorAll('.worktrees-row.is-queued').length")
            check("the rows still to remove are dimmed", dimmed > 0, f"got={dimmed}")
            page.screenshot(path=str(SHOT_DIR / f"worktrees-removal-progress{SUFFIX}"))

            # --- scenario 4 ------------------------------------------------
            page.click(f"{MODAL} .modal-foot .btn:has-text('Close')")
            page.wait_for_selector(MODAL, state="hidden", timeout=5000)
            open_modal(page)
            still = page.is_visible(PROGRESS)
            check("after a close and an open, the line is still there", still,
                  "(the run ended first)" if not still else page.inner_text(PROGRESS))
            off = page.evaluate(
                "() => [...document.querySelectorAll('.worktrees-modal .worktrees-remove')]"
                "  .every(b => b.disabled)"
            )
            check("every Remove button is off during the run", off)

            # --- scenario 5 ------------------------------------------------
            page.wait_for_function(
                "() => (document.querySelector('.wb-toast-text') || {}).textContent"
                f" === 'Removed {TREES} worktrees.'",
                timeout=120000,
            )
            check("the toast says how many went", True)
            page.screenshot(path=str(SHOT_DIR / f"worktrees-removal-toast{SUFFIX}"))
            check("the progress line is gone", not page.is_visible(PROGRESS))
            left = [str(t) for t in trees if t.exists()]
            check("every folder is gone", not left, f"left={left}")

            # --- scenario 6 ------------------------------------------------
            check("no page errors were thrown", not thrown, f"got={thrown}")
            browser.close()
    finally:
        stop(proc)

    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    check_floor = 11
    if len(results) != check_floor:
        print(f"[FAIL] the suite ran {len(results)} checks, expected {check_floor}", flush=True)
        sys.exit(1)
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
