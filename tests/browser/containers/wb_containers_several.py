"""Browser check: several rows of the Containers tab at one time (ADR-0105 D10, D16).

One pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR` and the REAL Docker of this
machine. Every object that it makes has the label `ralphy.check=1426` and a name that starts
with `ralphy-check-several`, and it removes only objects that have both.

Scenario a  a box shows under the pointer, and on every row while one is ticked
Scenario b  a search and the box of the group tick what shows
Scenario c  Restart and Stop of two ask first, and the containers do it
Scenario d  the 30 go in one removal; their named volumes stay, as nobody ticked them
Scenario e  a volume that a container without a tick uses stays, with "Remove all" ticked
Scenario f  the unused volumes go together
Scenario g  the page logs no error

Screenshots: .ralphy/screenshots/containers-1426/several-*.png
It needs Docker running and the image alpine:latest.
Run: python tests/browser/containers/wb_containers_several.py   (exit 0 = all pass)
"""

import os
import sys
import tempfile
import time
from pathlib import Path

from playwright.sync_api import sync_playwright

import detail_scenarios as detail
from wb_containers_1426 import IMAGE, LABEL, SHOTS, docker, labels, remove_containers, start_daemon
from wb_containers_apart import confirm, names, show
from wb_containers_owned import open_tab
from wb_resources_popup_1455 import baptize, build, check, errors_of, free_port, results, stop, wait_listening

PREFIX = "ralphy-check-several"
DEAD = [f"{PREFIX}-{n:02}" for n in range(1, 31)]
LIVE = [f"{PREFIX}-live-{n}" for n in (1, 2)]
# Each of the first eight containers has one; the keeper uses the first too.
DATA = [f"{PREFIX}-data-{n}" for n in range(1, 9)]
KEEPER = f"{PREFIX}-keeper"
COUNT, BAR = ".containers-several-count", ".containers-several"


def ours():
    return set(docker("ps", "-a", "--filter", f"label={LABEL}", "--filter", f"name=^{PREFIX}", "--format", "{{.Names}}").split())


def make():
    for name in DATA:
        docker("volume", "create", *labels(), name)
    for at, name in enumerate(DEAD):
        named = ["-v", f"{DATA[at]}:/data"] if at < len(DATA) else []
        docker("create", "--name", name, *labels(), "-v", "/scratch", *named, IMAGE, "true")
    docker("create", "--name", KEEPER, *labels(), "-v", f"{DATA[0]}:/data", IMAGE, "true")
    for name in LIVE:
        docker("run", "-d", "--init", "--name", name, *labels(), IMAGE, "sleep", "600")


def clean():
    """Only what has the label of the check and its name."""
    found = docker("ps", "-aq", "--no-trunc", "--filter", f"label={LABEL}", "--filter", f"name=^{PREFIX}").split()
    if found:
        remove_containers("docker", found)
    for name in docker("volume", "ls", "-q", "--filter", f"label={LABEL}").split():
        if name in DATA:
            docker("volume", "rm", name)


def line(page, name):
    return page.locator(f".containers-tick-line:has(.container-name:text-is('{name}'))")


def tick(page, name):
    line(page, name).hover()
    line(page, name).locator(".containers-tick").click()


def opacity(page, name):
    return line(page, name).locator(".containers-tick").evaluate("(box) => getComputedStyle(box).opacity")


def search(page, text):
    page.locator(".containers-search").fill(text)
    page.wait_for_timeout(400)


def group(page, name):
    return page.locator(f".container-group-line:has(.container-group span:text-is('{name}')):visible").first


def scenario_ticks(page):
    page.mouse.move(5, 5)
    check("a no box without the pointer", opacity(page, DEAD[0]) == "0")
    line(page, DEAD[0]).hover()
    page.wait_for_timeout(200)
    check("a a box under the pointer", opacity(page, DEAD[0]) == "1")
    tick(page, DEAD[0])
    check("a then on every row", opacity(page, DEAD[9]) == "1")
    check("a the bar takes the place of the filters", page.locator(BAR).is_visible() and not page.locator(".containers-search").is_visible())
    check("a no pane opened", not page.locator(".containers-detail").is_visible())
    page.screenshot(path=SHOTS / "several-rows.png")
    page.locator(".containers-several-clear").click()
    check("a and it is cleared", not page.locator(BAR).is_visible())


def scenario_act(page):
    search(page, f"{PREFIX}-live")
    group(page, "Single containers").locator(".containers-tick").click()
    began = lambda: [docker("inspect", "--format", "{{.State.StartedAt}}", name) for name in LIVE]  # noqa: E731
    before = began()
    page.locator(".containers-several-act", has_text="Restart 2").click()
    dialog = page.locator(".confirm-modal")
    check("c Restart asks first", dialog.locator(".modal-title").inner_text() == "Restart 2 containers?")
    page.screenshot(path=SHOTS / "several-restart.png")
    dialog.locator(".btn.accent").click()
    detail.until(page, lambda: not page.locator(BAR).is_visible(), 60)
    check("c both started again", all(a != b for a, b in zip(before, began())))
    group(page, "Single containers").locator(".containers-tick").click()
    page.locator(".containers-several-act", has_text="Stop 2").click()
    dialog.locator(".btn.accent").click()
    detail.until(page, lambda: not page.locator(BAR).is_visible(), 60)
    states = [docker("inspect", "--format", "{{.State.Running}}", name).strip() for name in LIVE]
    check("c and Stop stopped both", states == ["false", "false"], str(states))


def ask(page):
    page.locator(".containers-several-remove").click()
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=60000)


def removed(page):
    toast = page.locator(".wb-toast-text")
    toast.wait_for(state="visible", timeout=180000)
    said = toast.inner_text()
    page.locator(".wb-toast-close").click()
    return said


def scenario_remove(page):
    search(page, PREFIX)
    group(page, "Single containers").locator(".containers-tick").click()
    said = page.locator(COUNT).inner_text()
    check("b the search and the group tick what shows", said == "33 selected", said)
    for name in (KEEPER, *LIVE):
        tick(page, name)
    said = page.locator(COUNT).inner_text()
    check("b and three are taken out", said == "30 selected", said)
    ask(page)
    page.wait_for_timeout(300)
    page.screenshot(path=SHOTS / "several-dialog.png")
    summary = page.locator(".containers-removal-summary").first.inner_text()
    check("d the dialog counts them", "30 containers, 30 anonymous volumes." in summary, summary)
    ticked = page.locator(".containers-removal-data input").evaluate_all("(all) => all.filter((b) => b.checked).length")
    check("d no named volume is ticked", ticked == 0, str(ticked))
    began = time.monotonic()
    confirm(page)
    said = removed(page)
    print(f"       the removal of 30 containers took {time.monotonic() - began:.1f} s")
    check("d one toast says it", said == "Removed 30 containers.", said)
    check("d the three without a tick are there", ours() == {KEEPER, *LIVE}, str(ours()))
    check("d and every named volume", set(DATA) <= names("volumes"))


def scenario_shared(page):
    docker("create", "--name", DEAD[0], *labels(), "-v", f"{DATA[0]}:/a", "-v", f"{DATA[1]}:/b", "-v", f"{DATA[2]}:/c", IMAGE, "true")
    docker("create", "--name", DEAD[1], *labels(), "-v", f"{DATA[1]}:/b", IMAGE, "true")
    for name in DEAD[:2]:
        line(page, name).wait_for(state="visible", timeout=30000)
        tick(page, name)
    ask(page)
    page.locator(".containers-removal-row", has_text="Remove all 2 named volumes").locator("input").click()
    page.screenshot(path=SHOTS / "several-volumes-ticked.png")
    confirm(page)
    said = removed(page)
    check("e both containers go", said == "Removed 2 containers.", said)
    here = names("volumes")
    check("e their own volumes go, also a shared one", not {DATA[1], DATA[2]} & here)
    check("e the one of another container stays", DATA[0] in here)


def scenario_volumes(page):
    show(page, "volumes")
    search(page, f"{PREFIX}-data")
    group(page, "Unused, with a name").locator(".containers-tick").click()
    said = page.locator(COUNT).inner_text()
    check("f five unused volumes", said.startswith("5 selected"), said)
    ask(page)
    confirm(page)
    said = removed(page)
    check("f they go together", said == "Removed 5 volumes.", said)
    left = names("volumes") & set(DATA)
    check("f the one in use stays", left == {DATA[0]}, str(left))


def main():
    build()
    SHOTS.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1426_several_")
    baptize(store)
    port = free_port()
    base, daemon = f"http://127.0.0.1:{port}/", None
    log = open(Path(store) / "daemon.log", "w+", encoding="utf-8", errors="replace")
    try:
        clean()
        make()
        daemon = start_daemon(port, store, log)
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            errors = errors_of(page)
            open_tab(page, base)
            line(page, DEAD[0]).wait_for(state="visible", timeout=30000)
            scenario_ticks(page)
            scenario_act(page)
            scenario_remove(page)
            scenario_shared(page)
            scenario_volumes(page)
            # The page asks `/api/setup`, which a named daemon answers with 401.
            said = [error for error in errors if "401" not in error]
            check("g the page logs no error", not said, str(said))
            browser.close()
    finally:
        if daemon is not None:
            stop(daemon)
        clean()
        log.close()
    print(f"{sum(results)}/{len(results)} checks passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    os.environ.pop("CARGO_TARGET_DIR", None)
    sys.exit(main())
