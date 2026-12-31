"""A console that could not be ended stays as it is and says so.

One REAL daemon on a scratch store, with `session_test_child` as the agent.
Only the close request (`/api/sessions/close`) is made to fail, in the page.

  1  a switch to a worktree, the close answered 502
  2  the same switch, the close request with no answer
  3  a new conversation, the close answered 502
  4  the × of the window, the close answered 502
  5  the switch again with the close answered by the daemon: the console moves

Claims for 1 to 4: the same window and the same session stay, the record keeps
its worktree, and a toast says it. Then 0 page errors.

Run: python tests/browser/console/wb_console_end_refused.py   (exit 0 = all pass)
"""

import os
import socket
import subprocess
import sys
import tempfile

from playwright.sync_api import sync_playwright

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "worktree"))
import first_page  # noqa: E402
import wb_worktree_412 as T  # noqa: E402  the daemon, the fixture and the switcher

SAID = "Could not end the console. Try again."
TOAST = "() => document.querySelector('.wb-toast-text')?.textContent ?? ''"
WIN = "document.querySelector('.session-window')"


def confirm(page):
    page.wait_for_function(T.CONFIRM_OPEN, timeout=5000)
    page.locator(T.CONFIRM).click()


def switch_to(page, name):
    page.evaluate(f"() => ({T.SWITCHER})().click()")
    page.wait_for_function(T.MENU_OPEN, timeout=5000)
    T.click_menu_row(page, name)
    confirm(page)


def press(page, button):
    page.evaluate(f"(sel) => {WIN}.querySelector(sel).click()", arg=button)
    confirm(page)


def stays(page, what, act):
    """Do `act`, whose close fails, and check that nothing changed."""
    page.evaluate(f"() => {{ document.querySelector('.wb-toast')?.remove(); window.__old = {WIN}; }}")
    before = [s["id"] for s in T.sessions()]
    act()
    try:
        page.wait_for_function(f"(t) => ({TOAST})() === t", arg=SAID, timeout=5000)
    except Exception as e:  # the claim below reports it
        print("  no toast:", str(e).splitlines()[0], flush=True)
    T.check(f"{what}: a toast says it", page.evaluate(TOAST) == SAID, f"got={page.evaluate(TOAST)!r}")
    page.wait_for_timeout(1500)
    same = page.evaluate(f"() => {WIN} === window.__old && {WIN}._ending === false")
    T.check(f"{what}: the window is the same one", same)
    after = [s["id"] for s in T.sessions()]
    T.check(f"{what}: the session is the same one", len(after) == 1 and after == before, f"{before} -> {after}")
    recs = T.desk_records(page)
    T.check(f"{what}: the record stays in the primary tree", len(recs) == 1 and not recs[0].get("checkout"), f"got={recs!r}")


def scenarios(page, slug):
    answer = {"how": "502"}

    def close(route):
        if answer["how"] == "502":
            route.fulfill(status=502, body="no answer")
        elif answer["how"] == "lost":
            route.abort("connectionfailed")
        else:
            route.continue_()

    page.route("**/api/sessions/close*", close)
    first_page.hide_neighbor_bar(page)
    page.goto(T.BASE)
    T.wait_shell(page)
    T.open_project(page, slug)
    page.evaluate(f"() => {T.MENUS}.newConsole('claude')")
    page.wait_for_function(f"() => ({T.WINDOWS})() === 1", timeout=15000)
    T.check("the child printed READY", T.wait_flat_contains(page, 0, T.READY))
    page.evaluate(f"(s) => {T.CHECKOUTS}.ensureWorktreeListing(s, true)", arg=slug)
    page.wait_for_function(
        f"() => Object.values({T.CHECKOUTS}.worktreeListings).some((l) => (l?.worktrees || []).length === 1)",
        timeout=15000,
    )

    stays(page, "a refused switch", lambda: switch_to(page, "wt-a"))
    answer["how"] = "lost"
    stays(page, "a switch with no answer", lambda: switch_to(page, "wt-a"))
    answer["how"] = "502"
    stays(page, "a refused new conversation", lambda: press(page, ".session-new"))
    stays(page, "a refused close", lambda: press(page, ".session-close"))

    answer["how"] = "daemon"
    old = [s["id"] for s in T.sessions()]
    switch_to(page, "wt-a")
    page.wait_for_function(f"() => ({T.SWITCHER_TEXT})()?.trim() === 'wt-a'", timeout=15000)
    T.check("the next try moves the console", T.wait_flat_contains(page, 0, T.READY))
    rows = T.sessions()
    moved = len(rows) == 1 and rows[0]["checkout"] == "wt-a" and rows[0]["id"] not in old
    T.check("one session runs, in the worktree", moved, f"rows={rows!r}")


def main():
    T.build()
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        T.PORT = s.getsockname()[1]
    T.BASE = f"http://127.0.0.1:{T.PORT}/"
    store = tempfile.mkdtemp(prefix="wb_end_refused_")
    fixture = T.seed("wb_end_refused_repo_", "plain")
    slug = T.register_fixture(store, str(fixture))
    first_page.name_daemon(T.EXE, T.empty_env(store))
    subprocess.run([T.EXE, "worktree", "add", "wt-a"], cwd=str(fixture), check=True, capture_output=True)
    proc = T.launch(store)
    try:
        if not T.wait_listening(T.BASE):
            T.check("the daemon listens", False)
            sys.exit(1)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            page = browser.new_page(viewport={"width": 1440, "height": 900})
            thrown = []
            page.on("pageerror", lambda e: thrown.append(str(e)))
            scenarios(page, slug)
            T.check("0 page errors", not thrown, f"got={thrown}")
            browser.close()
    finally:
        T.stop(proc)
    # The count floor: an early exit must not report success on a few checks.
    sys.exit(0 if all(T.results) and len(T.results) == 20 else 1)


if __name__ == "__main__":
    main()
