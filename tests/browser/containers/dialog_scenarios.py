"""The removal and pull dialogs, for `wb_containers_1426.py`. Nothing is confirmed here: the
removals and the pull are in `wb_containers_cycle.py`.

Scenario aa  the removal dialog of a container starts on Cancel, so Enter removes nothing, and
             names it in its last line
Scenario bb  a compose project opens its dialog from its row
Scenario cc  the pull dialog refuses a mistyped name and takes a good one
Scenario dd  with a list that scrolls, the last line stays in view and has its named volumes, and
             the menu gives the focus back at Escape. The list is made up here and never sent.

Only objects of the check are opened.
"""

import json
from urllib.parse import parse_qs, urlsplit

import objects_scenarios as objects
import tabs_scenarios as tabs

CONTAINER = "ralphy-check-reporter"
PROJECT = "ralphy-check-shop"


def shut(page, modal):
    page.locator(f"{modal} .modal-foot .btn").first.click()
    page.locator(modal).wait_for(state="hidden", timeout=10000)


def of_container(page, check, shots, prefix):
    page.locator(".containers-lists .seg-btn", has_text="Containers").click()
    tabs.pick(page, CONTAINER)
    page.locator(".containers-more").click()
    page.locator(".containers-menu-remove").click()
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=30000)
    focused = page.evaluate("() => document.activeElement.className")
    check(f"aa {prefix}the dialog starts on Cancel", "containers-removal-cancel" in focused, focused)
    said = page.locator(".containers-removal-summary:visible").inner_text()
    check(f"aa {prefix}its last line names the container", said.startswith(f"Will be removed: container {CONTAINER}"), said)
    objects.shot(page, shots, f"{prefix}remove-container")
    page.keyboard.press("Enter")
    page.locator(".containers-removal-modal").wait_for(state="hidden", timeout=10000)
    state = page.locator(".containers-detail-state").inner_text()
    check(f"aa {prefix}Enter removed nothing", state == "Running", state)
    close = page.locator(".containers-detail .containers-detail-close")
    if close.is_visible():
        close.click()


def made_up(ident, name):
    """A plan with 30 named volumes, and rows that stay."""
    item = lambda kind, name, **more: {"kind": kind, "id": name, "name": name, "offered": True, "selected": False, **more}  # noqa: E731
    return {"state": "ready", "items": [
        {**item("container", name, selected=True), "id": ident},
        *(item("network", f"ralphy-check-net-{n}", offered=False, why="used-by", used_by=["a", "b", "c", "d"]) for n in range(8)),
        item("volume", "a1" * 32, selected=True, size=512),
        *(item("volume", f"ralphy-check-data-{n}", size=n * 700) for n in range(30)),
        item("image", "b2" * 32, tags=["ralphy-check-web:1426"], offered=False, why="history-not-read"),
    ]}


def of_long_list(page, check, shots, prefix):
    page.locator(".containers-lists .seg-btn", has_text="Containers").click()
    tabs.pick(page, CONTAINER)
    dots = page.locator(".containers-more")
    dots.click()
    page.wait_for_function("() => document.activeElement.classList.contains('containers-menu-remove')", timeout=5000)
    page.keyboard.press("Escape")
    page.locator(".containers-menu-remove").wait_for(state="hidden", timeout=5000)
    back = dots.evaluate("(button) => document.activeElement === button")
    check(f"dd {prefix}Escape closes the menu, and its button has the focus", back)

    def plan(route):
        ident = parse_qs(urlsplit(route.request.url).query)["id"][0]
        route.fulfill(status=200, content_type="application/json", body=json.dumps(made_up(ident, CONTAINER)))

    page.route("**/api/containers/removal?*", plan)
    dots.click()
    page.locator(".containers-menu-remove").click()
    volumes = page.locator(".containers-removal-data .containers-removal-row input")
    volumes.first.wait_for(state="visible", timeout=30000)
    objects.shot(page, shots, f"{prefix}remove-long-top")
    for n in range(5):
        volumes.nth(n).check()
    scrolls = page.locator(".containers-removal-body").evaluate("(body) => body.scrollHeight > body.clientHeight")
    said = page.locator(".containers-removal-summary:visible")
    box, foot = said.bounding_box(), page.locator(".containers-removal-confirm").bounding_box()
    seen = box["y"] >= 0 and box["y"] + box["height"] <= foot["y"] and foot["y"] + foot["height"] <= page.viewport_size["height"]
    check(f"dd {prefix}the last line is in view beside a list that scrolls", scrolls and seen, f"{scrolls} {box} {foot}")
    check(f"dd {prefix}it says how many named volumes go", "5 named volumes (" in said.inner_text(), said.inner_text())
    objects.shot(page, shots, f"{prefix}remove-long")
    shut(page, ".containers-removal-modal")
    page.unroute("**/api/containers/removal?*")
    close = page.locator(".containers-detail .containers-detail-close")
    if close.is_visible():
        close.click()


def of_project(page, check, shots, prefix):
    page.locator(".container-group-line", has_text=PROJECT).locator(".container-group-more").click()
    page.locator(".containers-menu-remove").click()
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=30000)
    title = page.locator(".containers-removal-modal .modal-title").inner_text()
    check(f"bb {prefix}the project has its dialog", title == f"Remove project {PROJECT}", title)
    objects.shot(page, shots, f"{prefix}remove-project")
    shut(page, ".containers-removal-modal")


def of_pull(page, check, shots, prefix):
    objects.show(page, "images")
    page.locator(".containers-pull-image").click()
    field = page.locator(".containers-pull-reference")
    field.fill("Not/A name")
    line = page.locator(".containers-pull-refused")
    # `x-show` draws on the next frame.
    line.wait_for(state="visible", timeout=5000)
    off = page.locator(".containers-pull-go").is_disabled()
    refused = line.is_visible()
    check(f"cc {prefix}a mistyped name is refused", off and refused, f"{off} {refused}")
    field.fill("alpine:latest")
    check(f"cc {prefix}a good one is taken", page.locator(".containers-pull-go").is_enabled())
    objects.shot(page, shots, f"{prefix}pull")
    shut(page, ".containers-pull-modal")


def run(page, check, shots, prefix=""):
    of_container(page, check, shots, prefix)
    of_long_list(page, check, shots, prefix)
    of_project(page, check, shots, prefix)
    of_pull(page, check, shots, prefix)
