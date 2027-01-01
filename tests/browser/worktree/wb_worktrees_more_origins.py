"""Browser check: a Worktrees row with many origins shows three and a Show more
button, and its icon, badge and Remove button line up with the name.

Fixture: the #1187 repo. Five console origins are open when the tree is made,
so the tree has five origins (every open origin that did not know the tree).

Scenario 1  the daemon is listening on a free port
Scenario 2  the CLI lists one Agent worktree with five origins
Scenario 3  the row shows three origins, "and 2 more", and Show more
Scenario 4  the icon, the badge and Remove are centered on the name line
            (within 1px); screenshot HERE
Scenario 5  Show more shows the five origins; Show less hides them again
Scenario 6  no page errors

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` and is stopped by its own
subprocess handle, never by name.

Writes .ralphy/screenshots/worktrees-more-origins.png (`-linux` off Windows).
Run: python tests/browser/worktree/wb_worktrees_more_origins.py   (exit 0 = all pass)
"""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import first_page  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from wb_worktrees_modal_1187 import (  # noqa: E402
    EXE, SHOT_DIR, build, daemon_env, free_port, git, ralphy, seed, stop, wait_listening,
)

SHOT = "worktrees-more-origins" + ("" if os.name == "nt" else "-linux") + ".png"
ROW = ".worktrees-modal .worktrees-row"
WHERE = f"{ROW} .worktrees-where"
# The vertical center of each cell of the row, and of the name line.
CENTERS = (
    "() => { const r = document.querySelector('.worktrees-modal .worktrees-row');"
    "  const mid = (sel) => { const b = r.querySelector(sel).getBoundingClientRect();"
    "    return b.top + b.height / 2; };"
    "  return { name: mid('.worktrees-name'), icon: mid('.worktrees-icon'),"
    "    badge: mid('.worktrees-cell .badge'), remove: mid('.worktrees-remove') }; }"
)

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def make_tree_with_origins(env, repo, count):
    ids = [f"console:{n}" for n in range(1, count + 1)]
    for i in ids:
        ralphy(env, "worktree", "origin", "start", "--repo", str(repo), "--id", i,
               "--vendor", "claude", "--owner-pid", str(os.getpid()))
    git(repo, "worktree", "add", ".claude/worktrees/agent-a", "-b", "agent-a")
    for i in ids:
        ralphy(env, "worktree", "origin", "end", "--repo", str(repo), "--id", i, "--format", "json")
    listing = json.loads(ralphy(env, "worktree", "list", "--format", "json", cwd=repo))
    return next((t for t in listing.get("trees", []) if t["kind"] == "agent-worktree"), None)


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    build()
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    env = daemon_env(tempfile.mkdtemp(prefix="wbmore_reg_"))
    repo = seed()
    ralphy(env, "daemon", "add", str(repo))
    first_page.name_daemon(EXE, env)
    proc = subprocess.Popen(
        [EXE, "daemon", "--port", str(port)], env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        if not wait_listening(base):
            check(f"daemon listening on {port}", False)
            sys.exit(1)
        check(f"daemon listening on {port}", True)
        time.sleep(5)

        tree = make_tree_with_origins(env, repo, 5)
        check("the CLI lists an Agent worktree with five origins",
              tree is not None and len(tree["origins"]) == 5, f"got={tree!r}")

        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            thrown = []
            page.on("pageerror", lambda e: thrown.append(str(e)))
            page.goto(base)
            page.wait_for_selector("li.project", state="visible", timeout=15000)
            page.hover("li.project .project-head")
            page.click("li.project .project-more")
            page.click(".project-dropdown .menu-item")
            page.wait_for_selector(ROW, state="visible", timeout=15000)

            where = page.inner_text(WHERE)
            check("the row shows three origins and how many more",
                  "Console 3 · claude, and 2 more" in where and "Console 4" not in where,
                  f"got={where!r}")
            more = page.inner_text(f"{WHERE} .worktrees-more").strip()
            check("the row has Show more", more == "Show more", f"got={more!r}")

            c = page.evaluate(CENTERS)
            off = {k: round(abs(v - c["name"]), 1) for k, v in c.items() if k != "name"}
            check("the icon, badge and Remove are centered on the name line",
                  all(v <= 1 for v in off.values()), f"offsets={off!r}")
            page.screenshot(path=str(SHOT_DIR / SHOT))
            check("screenshot written", (SHOT_DIR / SHOT).is_file(), SHOT)

            page.click(f"{WHERE} .worktrees-more")
            where = page.inner_text(WHERE)
            check("Show more shows every origin, then reads Show less",
                  "Console 5 · claude" in where and "more ·" not in where
                  and page.inner_text(f"{WHERE} .worktrees-more").strip() == "Show less",
                  f"got={where!r}")
            page.click(f"{WHERE} .worktrees-more")
            check("Show less hides them again", "Console 5" not in page.inner_text(WHERE))

            check("no page errors were thrown", not thrown, f"got={thrown}")
            browser.close()
    finally:
        stop(proc)

    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    check_floor = 9
    if len(results) != check_floor:
        print(f"[FAIL] the suite ran {len(results)} checks, expected {check_floor}", flush=True)
        sys.exit(1)
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
