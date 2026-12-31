"""The Update button of the Hosts dialog (#1602, ADR-0067 amendment of 2026-12-29).

A REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, with a stub HTTP peer behind a seeded
tunnel descriptor, as in `wb_hosts_497.py`. The daemon runs a stand-in for `ralphy host
update` (`RALPHY_EXE_OVERRIDE`): this script again, with `--stand-in`, which prints the JSON
lines of each step and waits for a file before it ends the update. No SSH runs.

Scenario 1  the row of an old host has its version and the Update button
Scenario 2  Update asks in the row: the versions, what ends, Cancel and Update
Scenario 3  the page is closed and opened again: the question is still there
Scenario 4  after the answer the row says what happens, and the button is away
Scenario 5  the end is in the row, and the page reads the versions again. The version itself
            stays: this host has no tunnel, and the daemon asks only a connected host
Scenario 6  Cancel removes what was sent, and the button is back
Scenario 7  Update all with a second host: one question, and a host that needs an answer of
            its own is skipped with the reason. This computer is not on the list: a build from
            source has nothing to take
Scenario 8  the end of an update goes away after 5 s, or when the dialog closes, and a reload does not
            bring it back
Scenario 9  at phone width no part of the row is outside the dialog

Needs `cargo build -p ralphy-cli --bin ralphy` first (the UI is embedded).
Run: python tests/browser/hosts/wb_host_update.py   (exit 0 = all pass)
"""

import json
import os
import sys
import tempfile
import time
from pathlib import Path

if "--stand-in" in sys.argv:
    here = Path(os.environ["WB_UPDATE_DIR"])
    step = sys.argv[sys.argv.index("--step") + 1] if "--step" in sys.argv else ""
    with (here / "steps").open("a", encoding="utf-8") as steps:
        steps.write(step + "\n")

    def say(event, **more):
        print(json.dumps({"event": event, **more}), flush=True)

    if step == "prepare":
        say("note", text="Sending the new version (20.0 MB).")
        say(
            "decision",
            **{"from": "v0.0.1", "to": "v0.2.0", "facts": {"runs": 0}},
            informs=["Ralphy does not start by itself when svrapp restarts."],
            asks="This closes 2 consoles on svrapp and stops their agents",
        )
    if step == "finish":
        say("changing")
        say("note", text="Installing the new version. This can take a few minutes.")
        while not (here / "go").exists():
            time.sleep(0.05)
        say("updated", version="v0.2.0")
    sys.exit(0)

from playwright.sync_api import sync_playwright  # noqa: E402

import wb_hosts_497 as hosts  # noqa: E402

hosts.PORT = 7498
BASE = f"http://127.0.0.1:{hosts.PORT}/"
WORK = Path(tempfile.mkdtemp(prefix="wb_host_update_"))
PANEL = ".host-update"
FIRST = f"[data-host=\"{hosts.PEER_ID}\"]"
SECOND_ID = "01ARZ3NDEKTSV4RRFFQ69G5FD8"
# As long as the version of a development build.
VERSION = "v0.0.1-rc.50-909-gdf987df"

answer = hosts.PeerStub.do_GET


def with_about(stub):
    if stub.path == "/api/about":
        stub._json(200, {"version": VERSION})
    else:
        answer(stub)


hosts.PeerStub.do_GET = with_about


def stand_in(daemon_dir):
    """Python in the place of `ralphy`: `host update …` runs the file `host` of the store, where
    the daemon starts its commands."""
    text = f"import runpy, sys\nsys.argv.append('--stand-in')\nrunpy.run_path({os.path.abspath(__file__)!r})\n"
    (Path(daemon_dir) / "host").write_text(text, encoding="utf-8")
    return sys.executable


def open_hosts(page):
    page.goto(BASE, wait_until="domcontentloaded")
    page.wait_for_selector(".side-add-host", state="visible", timeout=20000)
    page.wait_for_function("() => Alpine.store('projects').fleetPeers.length > 0", timeout=20000)
    page.click(".side-add-host")
    page.wait_for_selector(".host-list .host-row", state="visible", timeout=10000)


def shot(page, name):
    os.makedirs(hosts.SHOT_DIR, exist_ok=True)
    page.screenshot(path=os.path.join(hosts.SHOT_DIR, f"host-update-{name}.png"))


def scenarios(page):
    update = page.locator(f"{FIRST} .host-row .btn:text-is('Update')")
    open_hosts(page)
    # A development build measures the host against the latest release, which it reads first.
    for _ in range(10):
        if update.is_visible():
            break
        page.evaluate("() => Alpine.store('projects').loadRepos()")
        page.wait_for_timeout(1000)
    row = page.inner_text(f"{FIRST} .host-row-version")
    hosts.check("the row has the old version and the button", row == VERSION, row)
    shot(page, "row")

    update.click()
    agree = page.locator(f"{FIRST} {PANEL} .btn.accent")
    agree.wait_for(state="visible", timeout=15000)
    text = page.inner_text(f"{FIRST} {PANEL}")
    asks = "2 consoles" in text and "by itself" in text and "Cancel" in text
    hosts.check("the question is in the row", asks and not update.is_visible(), repr(text))
    shot(page, "question")

    open_hosts(page)
    agree.wait_for(state="visible", timeout=10000)
    hosts.check("another page has the same question", "2 consoles" in page.inner_text(f"{FIRST} {PANEL}"))

    agree.click()
    page.wait_for_function(
        f"() => document.querySelector('{FIRST} {PANEL}').innerText.includes('Installing the new')", timeout=15000
    )
    hosts.check("the row says what happens", not update.is_visible() and not agree.is_visible())
    shot(page, "changing")

    with page.expect_request("**/api/fleet", timeout=20000):
        (WORK / "go").touch()
    page.wait_for_function(f"() => document.querySelector('{FIRST} {PANEL}').innerText.trim() === 'Updated.'", timeout=5000)
    hosts.check("the end is in the row, and the page reads the versions again", True)
    shot(page, "done")

    open_hosts(page)
    update.click(timeout=15000)
    page.locator(f"{FIRST} {PANEL} .btn:text-is('Cancel')").click(timeout=15000)
    update.wait_for(state="visible", timeout=15000)
    steps = (WORK / "steps").read_text().split()
    hosts.check("Cancel removes what was sent", steps == ["prepare", "finish", "prepare", "discard"], str(steps))

    page.click(".host-all .btn:text-is('Update all')")
    page.wait_for_selector(".host-all .btn.accent", state="visible", timeout=5000)
    question = page.inner_text(".host-all p")
    hosts.check("one question names both hosts", "svrapp" in question and "second" in question, question)
    shot(page, "all-question")
    page.click(".host-all .btn.accent")
    page.wait_for_function(
        f"() => [...document.querySelectorAll('{PANEL}')]"
        ".filter(p => p.innerText.startsWith('Skipped. Click Update')).length === 2",
        timeout=15000,
    )
    steps = (WORK / "steps").read_text().split()[4:]
    hosts.check("each host with a question is skipped", steps == ["prepare", "discard"] * 2, str(steps))
    shot(page, "all-skipped")

    left = f"() => [...document.querySelectorAll('{PANEL}')].every(p => p.getClientRects().length === 0)"
    page.wait_for_timeout(3000)
    hosts.check("the end stays for a moment", not page.evaluate(left))
    page.wait_for_function(left, timeout=4000)
    open_hosts(page)
    page.wait_for_timeout(1000)
    hosts.check("the end goes away, also after a reload", page.evaluate(left))
    shot(page, "end-gone")
    page.click(".host-all .btn:text-is('Update all')")
    page.click(".host-all .btn.accent")
    # An end that comes after the dialog closed waits for the next open: both hosts end first.
    page.wait_for_function("() => Alpine.store('hostUpdates').job.active", timeout=5000)
    page.wait_for_function("() => !Alpine.store('hostUpdates').job.active", timeout=15000)
    hosts.check("the new end is on the screen", not page.evaluate(left))
    page.click("[role=dialog][aria-label=Hosts] .modal-x")
    page.click(".side-add-host")
    page.wait_for_selector(".host-list .host-row", state="visible", timeout=10000)
    hosts.check("closing the dialog ends it for good", page.evaluate(left))

    page.set_viewport_size({"width": 390, "height": 844})
    outside = page.evaluate(
        "() => { const d = document.querySelector('.host-item').getBoundingClientRect();"
        " return [...document.querySelectorAll('.host-row *')].filter(e => e.getClientRects().length"
        " && e.getBoundingClientRect().right > d.right + 1).map(e => e.outerHTML); }"
    )
    shot(page, "phone")
    hosts.check("the row fits a phone", outside == [], str(outside))


def main():
    daemon_dir = tempfile.mkdtemp(prefix="wb_host_update_daemon_")
    hosts.setup(daemon_dir)
    port = hosts.free_port()
    stub = hosts.start_peer_stub(port)
    first = hosts.seed_descriptor(daemon_dir, port, hosts.free_port(), [f'token = "{hosts.PEER_TOKEN}"'])
    second_port = hosts.free_port()
    second_stub = hosts.start_peer_stub(second_port)
    text = first.read_text(encoding="utf-8").replace(str(port), str(second_port))
    text = text.replace(hosts.PEER_ID, SECOND_ID).replace(hosts.PEER_NAME, "second")
    (first.parent / f"{SECOND_ID}.toml").write_text(text, encoding="utf-8")
    os.environ.update(RALPHY_EXE_OVERRIDE=stand_in(daemon_dir), WB_UPDATE_DIR=str(WORK))
    proc = hosts.launch(daemon_dir)
    thrown = []
    try:
        if not hosts.wait_listening(BASE) or proc.poll() is not None:
            print("[FAIL] the daemon did not start", flush=True)
            sys.exit(1)
        with sync_playwright() as p:
            browser = p.chromium.launch()
            page = browser.new_page(viewport={"width": 1400, "height": 900})
            page.on("pageerror", lambda e: thrown.append(str(e)))
            try:
                scenarios(page)
            except Exception:
                shot(page, "stopped")
                raise
            browser.close()
        hosts.check("no page errors were thrown", not thrown, str(thrown))
    finally:
        hosts.stop(proc)
        for server in (stub, second_stub):
            server.shutdown()
            server.server_close()
    print(f"\n{sum(hosts.results)}/{len(hosts.results)} checks passed", flush=True)
    sys.exit(0 if all(hosts.results) and len(hosts.results) == 10 else 1)


if __name__ == "__main__":
    main()
