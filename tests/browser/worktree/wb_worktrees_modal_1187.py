"""#1187 browser check: the `⋯` menu of a project row opens the Worktrees
modal, and Remove on a finished Agent worktree removes it at once.

Fixture: a repo on `main`, registered through `ralphy daemon add`. After the
daemon has started (its collector runs once at start), the script makes one
Agent worktree the way a console does: `ralphy worktree origin start`, then
`git worktree add .claude/worktrees/agent-a -b agent-a`, then `ralphy worktree
origin end`. Its branch is on `main`, so the tree is finished.

Scenario 1  the daemon is listening on a free port
Scenario 2  the CLI lists the tree as a finished Agent worktree
Scenario 3  the row's `⋯` button opens the menu; Worktrees has the badge 1
Scenario 4  Worktrees opens the modal: the primary and the Agent worktree,
            on the Ralphy tab, with origin and state; screenshot HERE
Scenario 5  Remove on the Agent worktree asks nothing, its row leaves the
            list, and its folder and branch are gone
Scenario 6  no page errors

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` and is stopped by its own
subprocess handle, never by name.

Writes .ralphy/screenshots/1187-worktrees-modal-2026-12-10.png (`-linux` off Windows).
Run: python tests/browser/worktree/wb_worktrees_modal_1187.py   (exit 0 = all pass)
"""

import json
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
SHOT = "1187-worktrees-modal-2026-12-10" + ("" if os.name == "nt" else "-linux") + ".png"
MODAL = ".worktrees-modal"
ROWS = (
    "() => [...document.querySelectorAll('.worktrees-modal .worktrees-row')]"
    "  .filter(e => e.offsetParent !== null)"
    "  .map(e => ({ path: e.querySelector('.worktrees-name').title,"
    "    where: e.querySelector('.worktrees-where').textContent.trim(),"
    "    badge: e.querySelector('.badge:not(.worktrees-outside)').textContent.trim(),"
    "    remove: !!e.querySelector('.worktrees-remove') }))"
)
# The modal's own state, printed when a removal does not land.
DIALOG_STATE = "() => JSON.parse(JSON.stringify(Alpine.$data(document.querySelector('[x-data=\"wbWorktreesDialog\"]')).wt))"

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


def ralphy(env, *args, cwd=None):
    return subprocess.run(
        [EXE, *args], cwd=cwd, env=env, check=True, capture_output=True, encoding="utf-8"
    ).stdout.strip()


def seed():
    """A committed repo on `main`; `.ralphy/` and `.claude/` are ignored, so the
    agent's tree does not dirty the primary."""
    d = Path(tempfile.mkdtemp(prefix="wb1187_")) / "plain"
    d.mkdir()
    (d / ".gitignore").write_bytes(b".ralphy/\n.claude/\n")
    (d / "README.md").write_bytes(b"# plain\n\nThe #1187 Worktrees fixture repo.\n")
    git(d, "init", "-b", "main")
    git(d, "config", "user.email", "wb1187@example.com")
    git(d, "config", "user.name", "wb1187")
    git(d, "config", "core.autocrlf", "false")
    git(d, "add", "-A")
    git(d, "commit", "-m", "fixture")
    return d


def daemon_env(daemon_dir):
    empty = tempfile.mkdtemp(prefix="wb1187_empty_")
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


def make_agent_tree(env, repo):
    """One Agent worktree, made as a console makes one, and its `trees` entry."""
    origin = ["--repo", str(repo), "--id", "console:wb1187"]
    ralphy(env, "worktree", "origin", "start", *origin, "--vendor", "claude", "--owner-pid", str(os.getpid()))
    git(repo, "worktree", "add", ".claude/worktrees/agent-a", "-b", "agent-a")
    ralphy(env, "worktree", "origin", "end", *origin, "--format", "json")
    listing = json.loads(ralphy(env, "worktree", "list", "--format", "json", cwd=repo))
    return next((t for t in listing.get("trees", []) if t["kind"] == "agent-worktree"), None)


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    build()
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    daemon_dir = tempfile.mkdtemp(prefix="wb1187_reg_")
    env = daemon_env(daemon_dir)
    repo = seed()
    ralphy(env, "daemon", "add", str(repo))
    first_page.name_daemon(EXE, env)
    agent_dir = repo / ".claude" / "worktrees" / "agent-a"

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
        # The collector runs once at daemon start; the tree is made after it.
        time.sleep(5)

        # --- scenario 2 ----------------------------------------------------
        tree = make_agent_tree(env, repo)
        check(
            "the CLI lists a finished Agent worktree",
            tree is not None and tree["state"] == "finished",
            f"got={tree!r}",
        )
        agent_path = tree["path"] if tree else ""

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

            # --- scenario 3: the row's menu ---------------------------------
            page.hover("li.project .project-head")
            page.click("li.project .project-more")
            page.wait_for_selector(".project-dropdown", state="visible", timeout=5000)
            page.wait_for_function(
                "() => (document.querySelector('.project-dropdown .chg-badge') || {}).textContent === '1'",
                timeout=15000,
            )
            item = page.evaluate(
                "() => { const b = document.querySelector('.project-dropdown .menu-item');"
                "  return { text: b.querySelector('span').textContent.trim(),"
                "    badge: b.querySelector('.chg-badge').textContent.trim(),"
                "    icon: !!document.querySelector('li.project .project-more svg.lucide-ellipsis') }; }"
            )
            check(
                "the menu shows Worktrees with the badge 1 under the ellipsis button",
                item == {"text": "Worktrees", "badge": "1", "icon": True},
                f"got={item!r}",
            )

            # --- scenario 4: the modal --------------------------------------
            page.click(".project-dropdown .menu-item")
            page.wait_for_selector(MODAL, state="visible", timeout=5000)
            page.wait_for_function(f"() => ({ROWS})().length === 1", timeout=15000)
            rows = page.evaluate(ROWS)
            check("the menu closed when the modal opened",
                  not page.is_visible(".project-dropdown"))
            check(
                "the Ralphy tab lists only the Agent worktree",
                [r["path"] for r in rows] == [agent_path],
                f"got={rows!r}",
            )
            check(
                "the Agent worktree row shows its origin and state, with Remove",
                "Console wb1187 · claude" in rows[0]["where"]
                and rows[0]["badge"] == "Finished"
                and rows[0]["remove"],
                f"got={rows[0]!r}",
            )
            check("Remove finished reads 1",
                  page.inner_text(f"{MODAL} .modal-foot .btn.accent").strip() == "Remove 1 finished")
            page.screenshot(path=str(SHOT_DIR / SHOT))
            check("screenshot written", (SHOT_DIR / SHOT).is_file(), SHOT)

            # --- scenario 5: Remove at once ---------------------------------
            page.click(f"{MODAL} .worktrees-remove")
            try:
                page.wait_for_function(f"() => ({ROWS})().length === 0", timeout=15000)
                left = True
            except Exception:
                left = False
            check("the removal ended with no error", left and page.evaluate(DIALOG_STATE)["error"] == "",
                  f"modal={page.evaluate(DIALOG_STATE)!r}")
            check("no confirm opened for a finished tree",
                  not page.evaluate("() => Alpine.store('modals').confirmModal.open"))
            check("the Ralphy tab says it has no agent worktree",
                  page.inner_text(f"{MODAL} .worktrees-empty").startswith("No agent worktrees."))
            page.click(f"{MODAL} .seg-btn:has-text('All')")
            check("the All tab shows the primary only",
                  [r["badge"] for r in page.evaluate(ROWS)] == ["Main"])
            check("its folder is gone", not agent_dir.exists(), str(agent_dir))
            check("its branch is gone", git(repo, "branch", "--list", "agent-a") == "")

            # --- scenario 6 -------------------------------------------------
            check("no page errors were thrown", not thrown, f"got={thrown}")
            browser.close()
    finally:
        stop(proc)

    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    check_floor = 15
    if len(results) != check_floor:
        print(f"[FAIL] the suite ran {len(results)} checks, expected {check_floor}", flush=True)
        sys.exit(1)
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
