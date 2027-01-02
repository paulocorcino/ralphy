"""Browser check: volumes and networks that no container takes along (ADR-0105 D16).

One pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR` and the REAL Docker of this
machine. It makes one volume and one network of its own, with the label `ralphy.check=1426`,
and removes them from their panes.

Scenario a  the volumes are in groups, and "Unused" keeps those that nothing uses
Scenario b  a container that takes the volume, or joins the network, after the dialog read its
            plan keeps it, and the page names that container
Scenario c  the same object goes when nothing uses it, and nothing else of Docker goes
Scenario d  a network of the engine has no Remove
Scenario e  the page logs no error

Screenshots: .ralphy/screenshots/containers-1426/apart-*.png
It needs Docker running and the image alpine:latest.
Run: python tests/browser/containers/wb_containers_apart.py   (exit 0 = all pass)
"""

import os
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

import detail_scenarios as detail
from wb_containers_1426 import IMAGE, SHOTS, docker, labels, remove_containers, start_daemon
from wb_containers_owned import LEFT, open_tab, wait_line
from wb_resources_popup_1455 import baptize, build, check, errors_of, free_port, results, stop, wait_listening

VOLUME, NETWORK, USER = "ralphy-check-volume", "ralphy-check-network", "ralphy-check-user"
LISTS = {"volumes": ("volume", "{{.Name}}"), "networks": ("network", "{{.Name}}")}


def names(kind):
    one, form = LISTS[kind]
    return set(docker(one, "ls", "--format", form).split())


def show(page, kind):
    page.locator(".containers-lists .seg-btn", has_text=kind.capitalize()).click()
    page.locator(".containers-object-row").first.wait_for(state="visible", timeout=30000)


def row_of(page, name):
    return page.locator(f".containers-object-row:has(.containers-object-text:text-is('{name}'))").first


def groups(page):
    return [text.split("\n")[0].strip() for text in page.locator(".containers-object-group:visible").all_inner_texts()]


def ask(page, name):
    row_of(page, name).click()
    button = page.locator(".containers-remove-object")
    detail.until(page, lambda: button.is_visible() and button.is_enabled(), 15)
    button.click()
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=30000)


def confirm(page):
    page.locator(".containers-removal-confirm").click()
    page.locator(".containers-removal-modal").wait_for(state="hidden", timeout=5000)


def scenario_lists(page):
    show(page, "volumes")
    found = groups(page)
    check("a the unused volumes with a name have a group", any("Unused, with a name" in one for one in found), str(found))
    page.screenshot(path=SHOTS / "apart-volumes.png")
    page.locator(".containers-unused .seg-btn", has_text="Unused").click()
    page.wait_for_timeout(500)
    found = groups(page)
    check("a Unused leaves the used ones out", found and not any(one.startswith("In use") for one in found), str(found))
    check("a and keeps ours", row_of(page, VOLUME).is_visible())


def scenario_object(page, kind, name, options):
    before = {one: names(one) for one in LISTS}
    show(page, kind)
    ask(page, name)
    page.screenshot(path=SHOTS / f"apart-{kind}-dialog.png")
    docker("run", "-d", "--name", USER, *labels(), *options, IMAGE, "true")
    confirm(page)
    said = wait_line(page, LEFT, "kept")
    check(f"b {kind}: it was kept", said == "Docker Linux · 1 kept", said)
    page.locator(".containers-left-show").click()
    said = page.locator(".containers-removal-kept").inner_text()
    check(f"b {kind}: and the page says for whom", said.endswith(f"was kept: used by {USER}."), said)
    page.locator(".containers-removal-cancel").click()
    page.locator(".containers-left-close").click()
    check(f"b {kind}: Docker has it", name in names(kind))

    remove_containers("docker", [docker("ps", "-aq", "--no-trunc", "--filter", f"name=^{USER}$")])
    button = page.locator(".containers-remove-object")
    detail.until(page, lambda: button.is_enabled(), 20)
    ask(page, name)
    confirm(page)
    toast = page.locator(".wb-toast-text")
    toast.wait_for(state="visible", timeout=15000)
    word = LISTS[kind][0]
    check(f"c {kind}: one toast says it", toast.inner_text() == f"Removed {word} {name}.", toast.inner_text())
    detail.until(page, lambda: row_of(page, name).count() == 0, 20)
    check(f"c {kind}: its row goes", row_of(page, name).count() == 0)
    gone = {one: sorted(before[one] - names(one)) for one in LISTS}
    check(f"c {kind}: only it left Docker", gone[kind] == [name], str(gone))
    page.locator(".wb-toast-close").click()


def scenario_engine(page):
    show(page, "networks")
    row_of(page, "bridge").click()
    page.locator(".containers-object-detail .containers-kv:visible").first.wait_for(state="visible", timeout=15000)
    check("d a network of the engine has no Remove", not page.locator(".containers-remove-object").is_visible())
    page.screenshot(path=SHOTS / "apart-networks.png")


def phone(browser, base):
    context = browser.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True)
    page = context.new_page()
    open_tab(page, base)
    for kind in LISTS:
        show(page, kind)
        page.screenshot(path=SHOTS / f"apart-{kind}-phone.png")


def main():
    build()
    SHOTS.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1426_apart_")
    baptize(store)
    port = free_port()
    base, daemon = f"http://127.0.0.1:{port}/", None
    log = open(Path(store) / "daemon.log", "w+", encoding="utf-8", errors="replace")
    try:
        docker("volume", "create", *labels(), VOLUME)
        docker("network", "create", *labels(), NETWORK)
        daemon = start_daemon(port, store, log)
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            errors = errors_of(page)
            open_tab(page, base)
            scenario_lists(page)
            phone(browser, base)
            scenario_object(page, "volumes", VOLUME, ["-v", f"{VOLUME}:/data"])
            scenario_object(page, "networks", NETWORK, ["--network", NETWORK])
            scenario_engine(page)
            # The page asks `/api/setup`, which a named daemon answers with 401.
            said = [error for error in errors if "401" not in error]
            check("e the page logs no error", not said, str(said))
            browser.close()
    finally:
        if daemon is not None:
            stop(daemon)
        remove_containers("docker", docker("ps", "-aq", "--no-trunc", "--filter", f"name=^{USER}$").split())
        if VOLUME in names("volumes"):
            docker("volume", "rm", VOLUME)
        if NETWORK in names("networks"):
            docker("network", "rm", NETWORK)
        if not all(results):
            log.seek(0)
            print("".join(text for text in log if " WARN " in text or "ERROR" in text))
        log.close()
    print(f"{sum(results)}/{len(results)} checks passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    os.environ.pop("CARGO_TARGET_DIR", None)
    sys.exit(main())
