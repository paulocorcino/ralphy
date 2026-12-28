"""Browser check: the Containers tab of this machine.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR` and the
REAL container engines of this machine. It makes three containers of its own,
with the label `ralphy.check=1426`, and removes them by ID. It selects, stops
and removes no other container.

Scenario a  the rail item under Changes opens the tab, with the host header
            and the engines
Scenario b  the two containers of the check's compose project are under it, the
            single one under "Single containers" with its exit code
Scenario c  "Running" and the text filter narrow the list
Scenario d  the switch in Settings turns the view off; the tab says so, its
            button opens the setting, and the rail title says why
Scenario e  the page logs no error

Screenshots: .ralphy/screenshots/containers-1426/

It needs Docker running and the image alpine:latest.
Run: python tests/browser/containers/wb_containers_1426.py   (exit 0 = all pass)
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "resources"))
from wb_resources_popup_1455 import (  # noqa: E402
    SHOT_DIR,
    baptize,
    build,
    check,
    errors_of,
    free_port,
    results,
    start_daemon,
    stop,
    wait_listening,
)

sys.stdout.reconfigure(encoding="utf-8")

SHOTS = SHOT_DIR / "containers-1426"
LABEL = "ralphy.check=1426"
PROJECT = "ralphy-check-shop"
IMAGE = "alpine:latest"
TAB = "Alpine.$data(document.querySelector('.containers-tab'))"


def docker(*args):
    done = subprocess.run(["docker", *args], capture_output=True, text=True, check=True)
    return done.stdout.strip()


def labels(*pairs):
    return [word for pair in (LABEL, *pairs) for word in ("--label", pair)]


def make_containers(made):
    """Two running containers of one compose project and one that ended with 3."""
    compose = f"com.docker.compose.project={PROJECT}"
    for service in ("api", "db"):
        published = ["-p", "127.0.0.1::8080"] if service == "api" else []
        made.append(
            docker(
                "run", "-d", "--name", f"ralphy-check-{service}", *published,
                *labels(compose, f"com.docker.compose.service={service}"),
                IMAGE, "sleep", "600",
            )
        )
    made.append(docker("run", "-d", "--name", "ralphy-check-once", *labels(), IMAGE, "sh", "-c", "exit 3"))
    docker("wait", made[-1])


def remove_containers(made):
    for container in made:
        subprocess.run(["docker", "rm", "-f", container], capture_output=True, check=False)


def shown(page):
    """(project, name, status) of each row of the check in the list."""
    return page.evaluate(
        f"""() => {TAB}.hosts().flatMap((h) => h.engines.flatMap((e) => e.groups.flatMap(
            (g) => g.rows.filter((c) => c.name.startsWith('ralphy-check-')).map((c) => [g.name, c.name, c.status]))))"""
    )


def scenario_open(page):
    rail = page.locator(".rail button")
    order = [rail.nth(i).get_attribute("title") or "" for i in range(rail.count())]
    at = order.index("Containers") if "Containers" in order else -1
    check("a the rail item is under Changes", at > 0 and order[at - 1] == "Changes", str(order))
    page.locator('.rail button[title="Containers"]').click()
    page.wait_for_function(f"() => {TAB}.daemons !== null", timeout=30000)
    check("a the host header shows", page.locator(".containers-tab .env-group").first.is_visible())
    engines = page.locator(".container-engine").all_inner_texts()
    check("a the engines show", len(engines) > 0, str(engines))


def scenario_groups(page):
    rows = {name: (project, status) for project, name, status in shown(page)}
    for name in ("ralphy-check-api", "ralphy-check-db"):
        check(f"b {name} is in its project", rows.get(name, ("",))[0] == PROJECT, str(rows.get(name)))
    once = rows.get("ralphy-check-once", ("", ""))
    check("b the ended one is single", once[0] == "Single containers", str(once))
    check("b and shows its code and when", once[1].startswith("Exited (3) · "), once[1])
    page.screenshot(path=str(SHOTS / "containers-read.png"))


def scenario_filters(page):
    page.locator(".containers-bar .seg-btn", has_text="Running").click()
    names = [row[1] for row in shown(page)]
    check("c Running leaves the ended one out", sorted(names) == ["ralphy-check-api", "ralphy-check-db"], str(names))
    page.locator(".containers-bar .seg-btn", has_text="All").click()
    page.locator(".containers-search").fill("ralphy-check-once")
    names = [row[1] for row in shown(page)]
    check("c the text filter keeps one", names == ["ralphy-check-once"], str(names))
    page.screenshot(path=str(SHOTS / "containers-filtered.png"))
    page.locator(".containers-search").fill("")


def scenario_off(page):
    page.locator('.rail button[title="Settings"]').click()
    page.locator(".settings-navitem", has_text="Containers").click()
    switch = page.locator(".containers-setting .switch")
    switch.wait_for(state="visible", timeout=15000)
    page.screenshot(path=str(SHOTS / "containers-setting.png"))
    switch.click()
    off = page.locator(".containers-off")
    off.wait_for(state="visible", timeout=15000)
    page.locator(".settings-modal .modal-x").click()
    check("d the tab says the view is off", off.is_visible())
    title = page.locator(".rail button[title^='Containers']").get_attribute("title")
    check("d the rail title says why", title == "Containers: turned off in Settings", str(title))
    page.screenshot(path=str(SHOTS / "containers-off.png"))
    page.locator(".containers-open-setting").click()
    switch.wait_for(state="visible", timeout=15000)
    check("d the button opens the setting", switch.is_visible())
    switch.click()
    page.locator(".containers-list").wait_for(state="visible", timeout=30000)
    page.locator(".settings-modal .modal-x").click()


def main():
    build()
    SHOTS.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1426_store_")
    baptize(store)
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    made = []
    daemon = None
    try:
        make_containers(made)
        daemon = start_daemon(port, store)
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            page_errors = errors_of(page)
            page.goto(base)
            page.wait_for_selector("[x-data]", timeout=15000)
            # The scratch daemon sees the operator's own daemon as another account.
            page.add_style_tag(content=".neighbor-bar { display: none !important; }")
            scenario_open(page)
            scenario_groups(page)
            scenario_filters(page)
            scenario_off(page)
            # The page asks `/api/setup`, which a named daemon answers with 401.
            errors = [e for e in page_errors if "401" not in e]
            check("e the page logs no error", not errors, str(errors))
            browser.close()
    finally:
        if daemon is not None:
            stop(daemon)
        remove_containers(made)
    print(f"{sum(results)}/{len(results)} checks passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    os.environ.pop("CARGO_TARGET_DIR", None)
    sys.exit(main())
