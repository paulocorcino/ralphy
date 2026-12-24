"""The menus of the Consoles view in a real browser.

One Playwright pass over a REAL daemon. The helper child stands in for the
vendor. Built on the helpers of `agents/wb_agent_state.py`.

- the menu of the `+` is whole inside the page, wide and on a phone, and its
  last row is the element a click there reaches (no panel clips it); a notice
  of the daemon may lie over the first one
- the rows of that menu are taller than the quota ring, so two rings do not touch
- a running plain console shows no dot
- the title bar has New conversation, and a right click on it opens the row menu
- Always on turns Sleep off in the open menu; a plain console has neither
- Settings turns the automatic sleep on, refuses a time below 10 minutes, and
  the row menu then says what keeps the console awake
- a console with no message sleeps only after a question, then shows its hint;
  its menu then has Start and no New conversation, and Start asks nothing

Boots a Localhost daemon on 7477 over a SCRATCH `RALPHY_DAEMON_DIR`. The
daemon is stopped by its own subprocess handle, NEVER by name.
`RALPHY_TEST_SKIP_BUILD=1` works as in `agents/wb_agent_state.py`.

Run: python tests/browser/consoles-view/wb_consoles_view_menus.py   (exit 0 = all pass)
"""

import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "agents"))

from playwright.sync_api import sync_playwright  # noqa: E402

import wb_agent_state as agents  # noqa: E402

PORT = 7477
BASE = f"http://127.0.0.1:{PORT}/"
SHOTS = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(HERE))), ".ralphy", "screenshots")

MENU = ".consoles-add .console-menu"
ROW = ".consoles-pane .console-row"
PLACE = (
    f"() => {{ const m = document.querySelector('{MENU}'); const r = m.getBoundingClientRect();"
    " const row = [...m.querySelectorAll('.dropdown-item')].at(-1).getBoundingClientRect();"
    " const hit = document.elementFromPoint(row.left + 4, row.top + row.height / 2);"
    " return { w: r.width, inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth"
    " && r.bottom <= innerHeight, reached: m.contains(hit) }; }"
)

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"{'PASS' if ok else 'FAIL'} {name} {detail}".rstrip(), flush=True)


def shot(page, name):
    os.makedirs(SHOTS, exist_ok=True)
    page.screenshot(path=os.path.join(SHOTS, f"consoles_view_menus_{name}.png"))


def plus_menu(page, name):
    page.click(".consoles-plus")
    page.wait_for_function(f"() => document.querySelector('{MENU}').offsetWidth > 0", timeout=5000)
    page.wait_for_timeout(200)
    at = page.evaluate(PLACE)
    check(f"{name}: the + menu is whole and in reach", at["w"] > 0 and at["inside"] and at["reached"], str(at))
    rows = page.evaluate(
        f"() => [...document.querySelectorAll('{MENU} .dropdown-item')].map((r) => r.offsetHeight)"
    )
    check(f"{name}: a row is at least 28px tall", len(rows) > 0 and min(rows) >= 28, str(rows))
    shot(page, f"plus_{name}")
    page.click(".consoles-plus")


def labels(page):
    return page.locator("#ctxmenu .ctx-item span").all_inner_texts()


def open_automatic_sleep(page):
    page.locator('button[title="Settings"]').click()
    page.locator(".settings-navitem", has_text="Automatic sleep").click()


def automatic_sleep(page):
    open_automatic_sleep(page)
    switch = page.locator("#automatic-sleep-on")
    minutes = page.locator("#automatic-sleep-minutes")
    minutes.wait_for(state="visible", timeout=5000)
    check("the automatic sleep starts off, at 60 minutes", not switch.is_checked() and minutes.input_value() == "60")
    with page.expect_response("**/api/command"):
        page.locator(".automatic-sleep .switch").click()
    minutes.fill("5")
    minutes.press("Tab")
    page.locator(".automatic-sleep > .sec-note").wait_for(state="visible", timeout=5000)
    check("5 minutes is refused and 60 stays", minutes.input_value() == "60" and switch.is_checked())
    shot(page, "automatic_sleep_refused")
    minutes.fill("45")
    with page.expect_response("**/api/command"):
        minutes.press("Tab")
    shot(page, "automatic_sleep")
    page.keyboard.press("Escape")
    open_automatic_sleep(page)
    page.wait_for_function("() => document.querySelector('#automatic-sleep-minutes')?.value === '45'", timeout=5000)
    check("the daemon keeps the setting", switch.is_checked() and minutes.input_value() == "45")
    idle = page.locator(".idle-agents")
    idle.get_by_text("0 agents are idle.").wait_for(timeout=5000)
    idle.get_by_role("button").click()
    idle.get_by_text("No agent is idle now.").wait_for(timeout=5000)
    check("the button says that no agent is idle", True)
    shot(page, "idle_agents_none")
    page.keyboard.press("Escape")


def awake_note(page, agent):
    """The note of the row menu; the daemon looks at the consoles each 30 s."""
    note = page.locator("#ctxmenu .ctx-note")
    for _ in range(40):
        agent.locator(".session-titlebar").click(button="right", position={"x": 150, "y": 10})
        if note.count():
            break
        page.keyboard.press("Escape")
        page.wait_for_timeout(1000)
    text = note.inner_text() if note.count() else ""
    check("the row menu says what keeps the console awake", text == "Stays awake: its conversation cannot continue", text)
    shot(page, "note")
    page.keyboard.press("Escape")


def start_from_menu(page):
    """Start in the row menu of the one stopped console, with no question."""
    stopped = page.locator("#stage > .session-window.placeholder")
    stopped.locator(".session-titlebar").click(button="right", position={"x": 150, "y": 10})
    found = labels(page)
    check("a stopped console has Start and no New conversation", "Start" in found and "New conversation…" not in found, str(found))
    check("the title bar hides New conversation too", not stopped.locator(".session-new").is_visible())
    shot(page, "start")
    page.locator("#ctxmenu .ctx-row .ctx-item").click()
    stopped.wait_for(state="detached", timeout=15000)
    check("Start asks nothing", page.locator(".wb-confirm").count() == 0)
    page.locator(".console-veil").wait_for(state="detached", timeout=15000)
    check("the console runs again", page.locator("#stage > .session-window .xterm").count() == 2)


def row_menus(page):
    page.evaluate(f"() => {agents.MENUS}.newConsole('claude')")
    page.wait_for_function(f"() => document.querySelectorAll('{ROW}').length === 1", timeout=15000)
    page.evaluate(f"() => {agents.MENUS}.newPlainConsole()")
    page.wait_for_function(f"() => document.querySelectorAll('{ROW}').length === 2", timeout=15000)
    page.wait_for_timeout(1500)
    dots = page.locator(f"{ROW} >> nth=1").locator(".dot").is_visible()
    check("a running plain console shows no dot", not dots)
    page.click(f"{ROW} >> nth=1", button="right")
    check("a plain console has no Sleep and no Always on", "Sleep" not in " ".join(labels(page)), str(labels(page)))
    check("a plain console has no switch", page.locator("#ctxmenu .ctx-switch").count() == 0)
    page.keyboard.press("Escape")

    agent = page.locator("#stage > .session-window").first
    new = agent.locator(".session-new")
    check("the title bar has New conversation", new.is_visible() and new.get_attribute("title") == "New conversation")
    agent.locator(".session-titlebar").click(button="right", position={"x": 150, "y": 10})
    sleep = page.locator("#ctxmenu .ctx-row .ctx-item")
    check("a right click on the title bar opens the row menu", sleep.is_visible(), str(labels(page)))
    page.locator("#ctxmenu .ctx-switch").click()
    page.wait_for_timeout(200)
    check("Always on turns Sleep off, and the menu stays", sleep.is_visible() and sleep.is_disabled())
    shot(page, "always_on")
    page.locator("#ctxmenu .ctx-switch").click()
    page.wait_for_timeout(200)
    check("Always on off gives Sleep back", sleep.is_enabled(), sleep.inner_text())
    page.keyboard.press("Escape")
    awake_note(page, agent)
    agent.locator(".session-titlebar").click(button="right", position={"x": 150, "y": 10})
    sleep.click()
    page.get_by_text("This conversation cannot continue: it ends.").wait_for(timeout=5000)
    page.get_by_role("button", name="Sleep", exact=True).click()
    hint = page.locator(".console-veil-hint")
    hint.wait_for(state="visible", timeout=15000)
    check("the hint shows with no hover", hint.inner_text() == "Stopped. Click to start.", hint.inner_text())
    shot(page, "asleep")
    start_from_menu(page)


def run(slug):
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
        page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
        page.set_default_timeout(8000)
        thrown = []
        page.on("pageerror", lambda e: thrown.append(str(e)))
        page.goto(BASE)
        agents.wait_shell(page)
        agents.open_project(page, slug)
        plus_menu(page, "wide")
        page.set_viewport_size({"width": 390, "height": 500})
        page.evaluate("() => { Alpine.$data(document.body).sideOpen = true; }")
        page.wait_for_timeout(300)
        plus_menu(page, "phone")
        page.set_viewport_size({"width": 1440, "height": 900})
        automatic_sleep(page)
        row_menus(page)
        check("no page errors were thrown", not thrown, f"got={thrown}")
        browser.close()


def main():
    agents.build()
    daemon_dir = tempfile.mkdtemp(prefix="wbconsoles_menus_")
    fixture = agents.seed("wbconsoles_", "plain")
    slug = agents.register_fixture(daemon_dir, str(fixture))
    proc = subprocess.Popen(
        [agents.EXE, "daemon", "--port", str(PORT)],
        env=agents.empty_env(daemon_dir),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        if agents.wait_listening(BASE):
            # The first start of a store opens the setup page over the ADE.
            with open(os.path.join(daemon_dir, "setup.toml"), "w", encoding="utf-8") as f:
                f.write('status = "done"\n')
            run(slug)
        else:
            check(f"daemon listening on {PORT}", False)
    finally:
        agents.stop(proc)
        shutil.rmtree(daemon_dir, ignore_errors=True)
        shutil.rmtree(fixture.parent, ignore_errors=True)
    sys.exit(0 if results and all(results) else 1)


if __name__ == "__main__":
    main()
