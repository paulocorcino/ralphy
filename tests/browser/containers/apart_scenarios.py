"""A volume and a network that no container takes along, for `cycle_scenarios.py`: each is kept
when a container takes it after the dialog read its plan, and goes when nothing uses it
(ADR-0105 D16).
"""

import detail_scenarios as detail

PART = "-apart"
TARGET = "() => Alpine.$data(document.querySelector('.containers-object-detail')).target.id"


def row(page, name):
    return page.locator(f".containers-object-row:has(.containers-object-text:text-is('{name}'))")


def ask(page):
    button = page.locator(".containers-remove-object")
    detail.until(page, lambda: button.is_visible() and button.is_enabled(), 60)
    button.click()
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=30000)


def confirm(page):
    page.locator(".containers-removal-confirm").click()
    page.locator(".containers-removal-modal").wait_for(state="hidden", timeout=10000)


def one(case, kind, name, options):
    page, lists, user = case.page, case.objects.lists, case.named(PART)
    plural = f"{kind}s"
    page.locator(".containers-lists .seg-btn", has_text=plural.capitalize()).click()
    page.locator(".side-refresh:visible").first.click()
    row(page, name).first.wait_for(state="visible", timeout=60000)
    row(page, name).first.click()
    ask(page)
    target = page.evaluate(TARGET)
    # It only has to hold the object: on Podman 3.4.4 a start of its network can fail.
    case.objects.create(user, options, ["true"])
    confirm(page)
    page.locator(".containers-left-show").click(timeout=60000)
    said = page.locator(".containers-removal-kept").inner_text()
    case.check(f"a {kind} that a container took is kept", f"used by {user}", said, user in said)
    case.check("the engine has it", True, name in lists()[plural])
    page.locator(".containers-removal-cancel").click()
    page.locator(".containers-left-close").click()

    case.objects.remove_one("container", user)
    before = lists()[plural]
    ask(page)
    confirm(page)
    case.within(60, f"the row of the {kind} goes", 0, lambda: row(page, name).count())
    case.check("only it left the engine", [name], sorted(before - lists()[plural]))
    case.removed += [(f"engine.{plural}.remove", target)] * 2


def step_apart(case):
    volume, network = case.named("-apart-data"), case.named("-apart-net")
    case.objects.volume(volume)
    case.objects.network(network)
    one(case, "volume", volume, ["-v", f"{volume}:/data"])
    one(case, "network", network, ["--network", network])
