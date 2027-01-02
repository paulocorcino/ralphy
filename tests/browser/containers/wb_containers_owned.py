"""Browser check: a removal that the daemon runs, seen by two pages (ADR-0105 D10).

One pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR` and the REAL Docker of this
machine, with a desktop page and a phone page. It makes two containers of its own, with the
label `ralphy.check=1426`, and removes them from the page.

Scenario a  Confirm closes the dialog, and both pages say what goes; a page that is loaded
            again says it too, and the engine offers no second removal
Scenario b  "Stop removing" on one page: the container that stops goes, its volume stays
Scenario c  both pages keep what was left; "Show" says why; closing it on one closes it on both
Scenario d  a removal with nothing left is one toast, and no line stays
Scenario e  the pages log no error

Screenshots: .ralphy/screenshots/containers-1426/owned-*.png
It needs Docker running and the image alpine:latest.
Run: python tests/browser/containers/wb_containers_owned.py   (exit 0 = all pass)
"""

import os
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

import detail_scenarios as detail
import tabs_scenarios as tabs
from wb_containers_1426 import IMAGE, SHOTS, docker, labels, ready, remove_containers, start_daemon
from wb_resources_popup_1455 import baptize, build, check, errors_of, free_port, results, stop, wait_listening

SLOW, QUICK = "ralphy-check-slow", "ralphy-check-quick"
RUNS = ".containers-removing:not(.containers-removal-left) .containers-removing-text"
LEFT = ".containers-removal-left .containers-removing-text"


def line(page, selector):
    found = page.locator(selector)
    return found.inner_text() if found.count() == 1 else ""


def wait_line(page, selector, text, seconds=20):
    detail.until(page, lambda: text in line(page, selector), seconds)
    return line(page, selector)


def open_tab(page, base):
    page.goto(base)
    ready(page)
    page.locator('.rail button[title="Containers"]').click()
    page.locator(".container-row").first.wait_for(state="visible", timeout=30000)


def ask(page, name):
    tabs.pick(page, name)
    page.locator(".containers-remove").click()
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=30000)
    page.locator(".containers-removal-confirm").click()
    page.locator(".containers-removal-modal").wait_for(state="hidden", timeout=5000)


def scenario_slow(desk, phone, base):
    ask(desk, SLOW)
    said = wait_line(desk, RUNS, "Removing")
    check("a the page says what goes", said == f"Docker Linux · Removing {SLOW} · 1 left", said)
    row = desk.locator(".container-row", has_text=SLOW).locator(".container-status").inner_text()
    check("a its row says so", row == "Removing…", row)
    check("a the other page says it too", "Removing" in wait_line(phone, RUNS, "Removing"))
    check("a no second removal is offered", desk.locator(".containers-remove").is_disabled())
    desk.screenshot(path=SHOTS / "owned-running.png")
    phone.screenshot(path=SHOTS / "owned-running-phone.png")
    open_tab(desk, base)
    check("a a page that is loaded again says it", "Removing" in wait_line(desk, RUNS, "Removing"))

    phone.locator(".containers-removing-stop").click()
    button = desk.locator(".containers-removing-stop")
    detail.until(desk, lambda: button.count() == 1 and button.inner_text() == "Stopping…", 10)
    check("b the other page says that it stops", button.is_disabled())
    for name, page in (("desk", desk), ("phone", phone)):
        said = wait_line(page, LEFT, "kept", 30)
        check(f"b {name}: the container went, its volume stayed", said == "Docker Linux · 1 removed, 1 kept", said)
    check("b Docker agrees", docker("ps", "-aq", "--filter", f"name=^{SLOW}$") == "")


def scenario_left(desk, phone):
    desk.locator(".containers-left-show").click()
    kept = desk.locator(".containers-removal-kept")
    kept.wait_for(state="visible", timeout=5000)
    said = kept.inner_text()
    check("c it says why", said.endswith("was kept: you stopped the removal."), said)
    desk.screenshot(path=SHOTS / "owned-left.png")
    phone.screenshot(path=SHOTS / "owned-left-phone.png")
    desk.locator(".containers-removal-cancel").click()
    phone.locator(".containers-left-close").click()
    for name, page in (("desk", desk), ("phone", phone)):
        detail.until(page, lambda page=page: page.locator(LEFT).count() == 0, 10)
        check(f"c {name}: the line is closed", page.locator(LEFT).count() == 0)


def scenario_quick(desk):
    ask(desk, QUICK)
    toast = desk.locator(".wb-toast-text")
    toast.wait_for(state="visible", timeout=10000)
    said = toast.inner_text()
    check("d one toast says it", said == f"Removed {QUICK}.", said)
    desk.screenshot(path=SHOTS / "owned-toast.png")
    check("d no line stays", desk.locator(".containers-removing").count() == 0)


def main():
    build()
    SHOTS.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1426_owned_")
    baptize(store)
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    made, volumes, daemon = [], [], None
    log = open(Path(store) / "daemon.log", "w+", encoding="utf-8", errors="replace")
    try:
        # `sleep` hears no stop signal as the first process, so its stop takes the whole 10 s.
        made.append(docker("run", "-d", "--name", SLOW, *labels(), "-v", "/kept", IMAGE, "sleep", "600"))
        volumes.append(docker("inspect", "-f", "{{(index .Mounts 0).Name}}", SLOW))
        made.append(docker("run", "-d", "--name", QUICK, *labels(), IMAGE, "true"))
        daemon = start_daemon(port, store, log)
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            desk = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            phone = browser.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True).new_page()
            errors = [errors_of(page) for page in (desk, phone)]
            for page in (desk, phone):
                open_tab(page, base)
            scenario_slow(desk, phone, base)
            scenario_left(desk, phone)
            scenario_quick(desk)
            # The page asks `/api/setup`, which a named daemon answers with 401.
            said = [e for of_page in errors for e in of_page if "401" not in e]
            check("e the pages log no error", not said, str(said))
            browser.close()
    finally:
        if daemon is not None:
            stop(daemon)
        there = docker("ps", "-aq", "--no-trunc", "--filter", "label=ralphy.check=1426").split()
        remove_containers("docker", [ident for ident in made if ident in there])
        for name in volumes:
            if name in docker("volume", "ls", "-q").split():
                docker("volume", "rm", name)
        if not all(results):
            log.seek(0)
            print("".join(text for text in log if " WARN " in text or "ERROR" in text))
        log.close()
    print(f"{sum(results)}/{len(results)} checks passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    os.environ.pop("CARGO_TARGET_DIR", None)
    sys.exit(main())
