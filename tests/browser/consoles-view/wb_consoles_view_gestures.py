"""The click and the double click on a row of the Consoles view in a real browser.

One Playwright pass per case over a REAL daemon. The helper child stands in for
the vendor. Built on the helpers of `agents/wb_agent_state.py`.

Case flash  a click on the row of a window in view -> the window gets the flash
            class and its border animation runs; the workspace scroll stays
Case slide  a double click on the row of a window out of view -> the workspace
            scroll changes over about 260 ms, in several steps, until the
            window is in view

Boots a Localhost daemon on 7477 over a SCRATCH `RALPHY_DAEMON_DIR`. The
daemon is stopped by its own subprocess handle, NEVER by name.
`RALPHY_TEST_SKIP_BUILD=1` and `RALPHY_TEST_TARGET_DIR` work as in
`agents/wb_agent_state.py`.

Prints `PASS <name>` or `FAIL <name>`. `--only flash|slide` runs one case.
Run: python tests/browser/consoles-view/wb_consoles_view_gestures.py   (exit 0 = all pass)
"""

import os
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "agents"))

from playwright.sync_api import sync_playwright  # noqa: E402

import wb_agent_state as agents  # noqa: E402

PORT = 7477
BASE = f"http://127.0.0.1:{PORT}/"

ROW = ".consoles-pane .console-row"
WS = "document.getElementById('workspace')"
WIN_OF = (
    "(i) => { const id = document.querySelectorAll('.consoles-pane .console-row')[i]"
    ".dataset.console; return [...document.querySelectorAll('#stage > .session-window')]"
    ".find((w) => w._deskId === id); }"
)
IN_VIEW = (
    f"(i) => {{ const w = ({WIN_OF})(i); const v = {WS}.getBoundingClientRect();"
    " const r = w.getBoundingClientRect();"
    " return r.left < v.right && r.right > v.left && r.top < v.bottom && r.bottom > v.top; }"
)
SCROLL = f"() => [{WS}.scrollLeft, {WS}.scrollTop]"
FLASHED = f"(i) => ({WIN_OF})(i).classList.contains('console-flash')"
ANIMATION = f"(i) => getComputedStyle(({WIN_OF})(i)).animationName"
SAMPLER = (
    f"() => {{ const ws = {WS}; const t0 = performance.now(); window.__scrolls = [];"
    " const tick = () => { window.__scrolls.push([performance.now() - t0, ws.scrollLeft, ws.scrollTop]);"
    " if (performance.now() - t0 < 1200) requestAnimationFrame(tick); };"
    " requestAnimationFrame(tick); }"
)

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}".rstrip(), flush=True)


def open_two_consoles(page):
    for _ in range(2):
        page.evaluate(f"() => {agents.MENUS}.newConsole('claude')")
    page.wait_for_function(f"() => ({agents.WINDOWS})() === 2", timeout=15000)
    page.wait_for_function(f"() => document.querySelectorAll('{ROW}').length === 2", timeout=15000)
    page.wait_for_timeout(800)


def case_flash(page):
    page.evaluate("() => { const ws = document.getElementById('workspace'); ws.scrollLeft = 0; ws.scrollTop = 0; }")
    page.wait_for_timeout(300)
    in_view = page.evaluate(IN_VIEW, 0)
    check("flash: the window of row 0 is in view", in_view)
    before = page.evaluate(SCROLL)
    page.click(f"{ROW} >> nth=0")
    page.wait_for_function(FLASHED, arg=0, timeout=2000)
    animation = page.evaluate(ANIMATION, 0)
    check("flash in view", animation == "console-flash", f"animation={animation!r}")
    page.wait_for_timeout(1200)
    check("flash: the class is removed after the animation", not page.evaluate(FLASHED, 0))
    after = page.evaluate(SCROLL)
    check("flash: the workspace scroll is unchanged", before == after, f"before={before} after={after}")


def case_slide(page):
    page.evaluate(
        f"() => {{ const ws = {WS}; ws.scrollLeft = ws.scrollWidth; ws.scrollTop = ws.scrollHeight; }}"
    )
    page.wait_for_timeout(600)
    out_of_view = False
    for i in (0, 1):
        if not page.evaluate(IN_VIEW, i):
            out_of_view = True
            break
    check("slide: a window is out of view", out_of_view, f"scroll={page.evaluate(SCROLL)}")
    target = i if out_of_view else 0
    start = page.evaluate(SCROLL)
    page.evaluate(SAMPLER)
    page.dblclick(f"{ROW} >> nth={target}")
    page.wait_for_timeout(1300)
    samples = page.evaluate("() => window.__scrolls")
    moved = [s for s in samples if [s[1], s[2]] != start]
    final = page.evaluate(SCROLL)
    steps = len({(round(s[1]), round(s[2])) for s in samples})
    span = (moved[-1][0] - moved[0][0]) if moved else 0
    last_change = max((s[0] for s in samples if [s[1], s[2]] != final), default=0)
    first_change = min((s[0] for s in samples if [s[1], s[2]] != start), default=0)
    duration = last_change - first_change
    ok = bool(moved) and steps >= 4 and 120 <= duration <= 600 and page.evaluate(IN_VIEW, target)
    check(
        "double click slides",
        ok,
        f"start={start} final={final} steps={steps} duration={duration:.0f}ms span={span:.0f}ms",
    )


def run_case(case):
    daemon_dir = tempfile.mkdtemp(prefix="wbconsoles_gest_")
    fixture = agents.seed("wbconsoles_", "plain")
    slug = agents.register_fixture(daemon_dir, str(fixture))
    proc = subprocess.Popen(
        [agents.EXE, "daemon", "--port", str(PORT)],
        env=agents.empty_env(daemon_dir),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        if not agents.wait_listening(BASE):
            check(f"daemon listening on {PORT}", False)
            return
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            size = {"width": 1440, "height": 900} if case == "flash" else {"width": 900, "height": 600}
            page = browser.new_context(viewport=size).new_page()
            thrown = []
            page.on("pageerror", lambda e: thrown.append(str(e)))
            page.goto(BASE)
            agents.wait_shell(page)
            agents.open_project(page, slug)
            open_two_consoles(page)
            if case == "flash":
                case_flash(page)
            else:
                case_slide(page)
            check(f"{case}: no page errors were thrown", not thrown, f"got={thrown}")
            browser.close()
    finally:
        agents.stop(proc)
        shutil.rmtree(daemon_dir, ignore_errors=True)
        shutil.rmtree(fixture.parent, ignore_errors=True)


def main():
    only = sys.argv[sys.argv.index("--only") + 1] if "--only" in sys.argv else None
    agents.build()
    if only in (None, "flash"):
        run_case("flash")
    if only in (None, "slide"):
        run_case("slide")
    sys.exit(0 if results and all(results) else 1)


if __name__ == "__main__":
    main()
