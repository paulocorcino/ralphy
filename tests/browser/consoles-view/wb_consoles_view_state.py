"""The state of a row of the Consoles view in a real browser: a working agent
shows the braille spinner, a waiting agent a dot with a halo, and under
`prefers-reduced-motion: reduce` both stand still.

One Playwright pass per case over a REAL daemon. The helper child stands in for
the vendor; the script stands in for `ralphy hook status` by appending lines to
the session's `<store>/sessions/<id>.agent-status.jsonl`. Built on the helpers
of `agents/wb_agent_state.py`.

Case motion   a `UserPromptSubmit` line -> the spinner text changes within
              300 ms; an `PreToolUse` line for `AskUserQuestion` -> the halo's `box-shadow`
              changes over 1.6 s
Case reduced  the same lines in a page that asks for reduced motion -> the
              spinner text and the halo stay the same for 1 s
Case background  a `Stop` line with 3 background tasks, 1 a subagent -> a bot
              chip with 1, a terminal chip with 2, the tasks in the tooltip
              and a muted spinner; a lead `PreToolUse` line -> the spinner is
              in `--live` again. Writes a screenshot of the row.

Boots a Localhost daemon on 7473 over a SCRATCH `RALPHY_DAEMON_DIR`. The
daemon is stopped by its own subprocess handle, NEVER by name.
`RALPHY_TEST_SKIP_BUILD=1` and `RALPHY_TEST_TARGET_DIR` work as in
`agents/wb_agent_state.py`.

Prints `PASS <name>` or `FAIL <name>`. `--only motion|reduced|background` runs one case.
Run: python tests/browser/consoles-view/wb_consoles_view_state.py   (exit 0 = all pass)
"""

import json
import os
import subprocess
import sys
import tempfile
import urllib.request

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "agents"))

from playwright.sync_api import sync_playwright  # noqa: E402

import wb_agent_state as agents  # noqa: E402

PORT = 7473
BASE = f"http://127.0.0.1:{PORT}/"
FRAMES = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"

SPIN = ".consoles-pane .console-row-spin"
SPIN_TEXT = f"() => {{ const s = document.querySelector('{SPIN}');" \
    " return s && s.offsetParent !== null ? s.textContent : null; }"
HALO = ".consoles-pane .console-row .dot.halo"
HALO_SHADOW = f"() => {{ const d = document.querySelector('{HALO}');" \
    " return d && d.offsetParent !== null ? getComputedStyle(d).boxShadow : null; }"

ROW = ".consoles-pane .console-row"
TASKS = f"""() => {{ const t = document.querySelector('{ROW} .console-row-tasks');
  if (!t || t.offsetParent === null) return null;
  const chips = [...t.querySelectorAll('.console-row-task')].filter((c) => c.offsetParent !== null);
  return {{ title: t.title, chips: chips.map((c) => [c.querySelector('svg')?.dataset.lucide ?? '',
    c.textContent.trim()]) }}; }}"""
SPIN_COLOR = f"() => {{ const s = document.querySelector('{SPIN}');" \
    " return s && s.offsetParent !== null ? getComputedStyle(s).color : null; }"
CSS_COLOR = """(name) => { const p = document.createElement('span');
  p.style.color = `var(${name})`; document.body.append(p);
  const c = getComputedStyle(p).color; p.remove(); return c; }"""

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}".rstrip(), flush=True)


def launch(daemon_dir):
    return subprocess.Popen(
        [agents.EXE, "daemon", "--port", str(PORT)],
        env=agents.empty_env(daemon_dir),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def sessions():
    with urllib.request.urlopen(BASE + "api/sessions", timeout=5) as r:
        return json.load(r)


def wait_true(page, js, timeout=15000):
    try:
        page.wait_for_function(js, timeout=timeout)
        return True
    except Exception:
        return False


def changes(page, js, timeout_ms):
    """True when `js` answers a value different from its first answer within `timeout_ms`."""
    first = page.evaluate(js)
    if first is None:
        return False
    try:
        page.wait_for_function(f"(first) => ({js})() !== first", arg=first, timeout=timeout_ms)
        return True
    except Exception:
        return False


def stays(page, js, ms):
    """True when `js` answers the same non-null value across `ms`."""
    first = page.evaluate(js)
    page.wait_for_timeout(ms)
    return first is not None and page.evaluate(js) == first


def stop_with_tasks(daemon_dir, sid, tasks, subagents):
    """Stand in for a Claude `Stop` that counts background tasks."""
    line = json.dumps({"event": "Stop", "background": tasks, "background_subagents": subagents,
                       "ts": "2026-09-15T10:01:00-03:00"})
    with open(agents.status_file(daemon_dir, sid), "a", encoding="utf-8") as f:
        f.write(line + "\n")


def background_checks(page, daemon_dir, sid):
    agents.hook(daemon_dir, sid, "UserPromptSubmit")
    wait_true(page, f"() => ({SPIN_TEXT})() !== null")
    live = page.evaluate(CSS_COLOR, "--live")
    muted = page.evaluate(CSS_COLOR, "--text-muted")
    stop_with_tasks(daemon_dir, sid, 3, 1)
    shown = wait_true(page, f"() => ({TASKS})() !== null")
    tasks = page.evaluate(TASKS)
    want = [["bot", "1"], ["square-terminal", "2"]]
    check("background: a chip per kind", shown and tasks["chips"] == want, f"got={tasks}")
    title = tasks["title"] if tasks else None
    check("background: the tooltip names the tasks",
          title == "Background tasks: 1 subagent, 2 shells", f"got={title!r}")
    faint = wait_true(page, f"() => ({SPIN_COLOR})() === {json.dumps(muted)}", 5000)
    check("background: the spinner is muted", faint, f"got={page.evaluate(SPIN_COLOR)} muted={muted}")
    os.makedirs(agents.SHOT_DIR, exist_ok=True)
    page.locator(".consoles-pane").screenshot(
        path=os.path.join(agents.SHOT_DIR, "consoles-view-background-chips.png"))
    agents.hook(daemon_dir, sid, "PreToolUse", "Bash")
    again = wait_true(page, f"() => ({SPIN_COLOR})() === {json.dumps(live)}", 5000)
    check("background: the spinner is live when the lead acts", again,
          f"got={page.evaluate(SPIN_COLOR)} live={live}")


def run_case(case, browser_args, new_context):
    daemon_dir = tempfile.mkdtemp(prefix="wbconsoles_state_")
    slug = agents.register_fixture(daemon_dir, str(agents.seed("wbconsoles_", "plain")))
    proc = launch(daemon_dir)
    try:
        if not agents.wait_listening(BASE):
            check(f"daemon listening on {PORT}", False)
            return
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=browser_args)
            page = new_context(browser).new_page()
            thrown = []
            page.on("pageerror", lambda e: thrown.append(str(e)))
            page.goto(BASE)
            agents.wait_shell(page)
            agents.open_project(page, slug)
            page.evaluate(f"() => {agents.MENUS}.newConsole('claude')")
            page.wait_for_function(f"() => ({agents.WINDOWS})() === 1", timeout=15000)
            check("the child printed READY", agents.wait_flat_contains(page, 0, agents.READY))
            sid = sessions()[0]["id"]
            if case == "background":
                background_checks(page, daemon_dir, sid)
                check(f"{case}: no page errors were thrown", not thrown, f"got={thrown}")
                browser.close()
                return

            agents.hook(daemon_dir, sid, "UserPromptSubmit")
            shown = wait_true(page, f"() => ({SPIN_TEXT})() !== null")
            check(f"{case}: a working row shows the spinner", shown)
            frame = page.evaluate(SPIN_TEXT)
            check(f"{case}: the spinner is a braille frame", frame is not None and frame in FRAMES, f"got={frame!r}")
            spin_ok = changes(page, SPIN_TEXT, 300) if case == "motion" else stays(page, SPIN_TEXT, 1000)

            agents.hook(daemon_dir, sid, "PreToolUse", "AskUserQuestion", "which port?")
            shown = wait_true(page, f"() => ({HALO_SHADOW})() !== null")
            check(f"{case}: a waiting row shows the haloed dot", shown)
            halo_ok = changes(page, HALO_SHADOW, 1600) if case == "motion" else stays(page, HALO_SHADOW, 1000)
            if case == "motion":
                check("spinner and halo move", spin_ok and halo_ok, f"spinner={spin_ok} halo={halo_ok}")
            else:
                check("reduced motion stands still", spin_ok and halo_ok, f"spinner={spin_ok} halo={halo_ok}")
            check(f"{case}: no page errors were thrown", not thrown, f"got={thrown}")
            browser.close()
    finally:
        agents.stop(proc)


def main():
    only = sys.argv[sys.argv.index("--only") + 1] if "--only" in sys.argv else None
    agents.build()
    args = ["--disable-webgl", "--disable-gpu"]
    size = {"width": 1440, "height": 900}
    if only in (None, "motion"):
        run_case("motion", args, lambda b: b.new_context(viewport=size))
    if only in (None, "reduced"):
        run_case("reduced", args, lambda b: b.new_context(viewport=size, reduced_motion="reduce"))
    if only in (None, "background"):
        run_case("background", args, lambda b: b.new_context(viewport=size))
    sys.exit(0 if results and all(results) else 1)


if __name__ == "__main__":
    main()
