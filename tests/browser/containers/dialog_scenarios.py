"""The removal and pull dialogs, for `wb_containers_1426.py`. Nothing is confirmed here: the
removals and the pull are in `wb_containers_cycle.py`.

Scenario aa  the removal dialog of a container starts on Cancel, so Enter removes nothing, and
             names it in its last line
Scenario bb  a compose project opens its dialog from its row
Scenario cc  the pull dialog refuses a mistyped name and takes a good one

Only objects of the check are opened.
"""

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
    said = page.locator(".containers-removal-summary").inner_text()
    check(f"aa {prefix}its last line names the container", said.startswith(f"Will be removed: container {CONTAINER}"), said)
    objects.shot(page, shots, f"{prefix}remove-container")
    page.keyboard.press("Enter")
    page.locator(".containers-removal-modal").wait_for(state="hidden", timeout=10000)
    state = page.locator(".containers-detail-state").inner_text()
    check(f"aa {prefix}Enter removed nothing", state == "Running", state)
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
    of_project(page, check, shots, prefix)
    of_pull(page, check, shots, prefix)
