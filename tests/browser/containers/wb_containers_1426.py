"""Browser check: the Containers tab of this machine and of its peers.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR` and the
REAL container engines of this machine. It makes nine Docker containers of its
own, and two of WSL containers where `wslc` is installed, with the label
`ralphy.check=1426`, and removes them by ID. It selects, stops and removes no
other container.

Scenario a  the rail item under Changes opens the tab, with the host header
            and the engines
Scenario b  the two containers of the check's compose project are under it, the
            single one under "Single containers" with its exit code
Scenario f  a running row shows its CPU and memory, an ended one a dash; a
            container that starts, and one that stops, change the open list
Scenario g  the WSL containers engine shows its rows with their load, and a
            container that starts there comes by itself
Scenario c  "Running" and the text filter narrow the list
Scenario d  the switch in Settings turns the view off; the tab says so, its
            button opens the setting, and the rail title says why
Scenario e  the page logs no error
Scenarios h to l are the detail pane, its operations and errors, its shell and
            the phone:
            `detail_scenarios.py`
Scenarios m to o are the hosts, with scratch peers on this machine:
            `hosts_scenarios.py`

Scenarios u to z are the Images, Volumes and Networks lists, on the desk and on a phone:
            `objects_scenarios.py`

Scenarios p to t are the Stats, Origin and Network tabs and "Show values", on the desk and
            on a phone: `tabs_scenarios.py`

Screenshots: .ralphy/screenshots/containers-1426/

It needs Docker running and the image alpine:latest, in WSL containers too.
Run: python tests/browser/containers/wb_containers_1426.py   (exit 0 = all pass)
With `list`, `detail`, `tabs`, `lists` or `hosts` after it, only those scenarios run.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

import detail_scenarios as detail
import hosts_scenarios as hosts
import dialog_scenarios as dialogs
import objects_scenarios as lists
import tabs_scenarios as tabs

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "resources"))
from wb_resources_popup_1455 import (  # noqa: E402
    REPO_ROOT,
    SHOT_DIR,
    baptize,
    build,
    check,
    errors_of,
    free_port,
    results,
    scratch_env,
    stop,
    wait_listening,
)

sys.stdout.reconfigure(encoding="utf-8")

SHOTS = SHOT_DIR / "containers-1426"
LABEL = "ralphy.check=1426"
PROJECT = "ralphy-check-shop"
IMAGE = "alpine:latest"
TAB = "Alpine.$data(document.querySelector('.containers-tab'))"


BUSY = "while :; do i=0; while [ $i -lt 900 ]; do i=$((i+1)); done; sleep 0.05; done"
DASH = "\u2014"


def engine(program, *args):
    done = subprocess.run([program, *args], capture_output=True, encoding="utf-8", check=True)
    return done.stdout.strip()


def docker(*args):
    return engine("docker", *args)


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


def start_one(program, name, made):
    """A busy single container of `program`, for the load and the events."""
    made.append(engine(program, "run", "-d", "--name", name, *labels(), IMAGE, "sh", "-c", BUSY))


def remove_containers(program, made):
    for container in made:
        subprocess.run([program, "rm", "-f", container], capture_output=True, check=False)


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


def load_of(page, name):
    """(engine, CPU text, memory text, status) of the row `name`, or None."""
    return page.evaluate(
        f"""(name) => {{
          for (const h of {TAB}.hosts()) for (const e of h.engines) for (const g of e.groups)
            for (const c of g.rows) if (c.name === name) return [e.name, c.cpu, c.memory, c.status];
          return null;
        }}""",
        name,
    )


def comes(page, what, name, ready, seconds=25):
    """Checks that the row `name` gets `ready`, with no click and no reload."""
    row = None
    for _ in range(seconds * 4):
        row = load_of(page, name)
        if ready(row):
            break
        page.wait_for_timeout(250)
    check(what, ready(row), str(row))


def has_load(row):
    return row is not None and row[1].endswith("%") and row[2].endswith("B")


def scenario_live(page, made):
    comes(page, "f a running row has its CPU and memory", "ralphy-check-api", has_load)
    once = load_of(page, "ralphy-check-once")
    check("f an ended one has a dash", once is not None and once[1:3] == [DASH, DASH], str(once))
    start_one("docker", "ralphy-check-late", made)
    comes(page, "f a new container comes by itself", "ralphy-check-late", lambda row: row is not None, 5)
    comes(page, "f and gets its load", "ralphy-check-late", has_load)
    check("f the Live mark shows", page.locator(".containers-live").is_visible())
    load = page.locator(".containers-host-load").first.inner_text()
    check("f the host shows its load", load.startswith("CPU") and "Mem" in load, load)
    page.screenshot(path=str(SHOTS / "containers-live.png"))
    docker("stop", "-t", "0", made[-1])
    ended = lambda row: row is not None and row[3].startswith("Exited") and row[1] == DASH  # noqa: E731
    comes(page, "f a stopped one says so", "ralphy-check-late", ended, 10)


def scenario_wslc(page, made):
    comes(page, "g the WSL container is in the list", "ralphy-check-wsl", has_load)
    row = load_of(page, "ralphy-check-wsl")
    check("g under its engine", row is not None and row[0] == "WSL containers", str(row))
    start_one("wslc", "ralphy-check-wsl-late", made)
    comes(page, "g a new one comes by itself", "ralphy-check-wsl-late", lambda row: row is not None, 5)
    comes(page, "g and gets its load", "ralphy-check-wsl-late", has_load)
    head = page.locator(".container-engine", has_text="WSL containers")
    head.scroll_into_view_if_needed()
    line = page.locator(".container-engine-line", has=head)
    line.locator(".container-engine-info").click()
    page.locator(".container-versions:visible").first.wait_for(timeout=5000)
    versions = page.locator(".container-versions:visible").all_inner_texts()
    said = [text for text in versions if re.fullmatch(r"Docker engine [\d.]+ · wslc [\d.]+", text)]
    check("g its info button shows the versions", len(said) == 1, str(versions))
    page.screenshot(path=str(SHOTS / "containers-wslc.png"))


def scenario_filters(page):
    page.locator(".containers-filter .seg-btn", has_text="Running").click()
    names = {row[1] for row in shown(page)}
    ended = {"ralphy-check-once", "ralphy-check-late"}
    running = {"ralphy-check-api", "ralphy-check-db"}
    check("c Running leaves the ended ones out", running <= names and not ended & names, str(names))
    page.locator(".containers-filter .seg-btn", has_text="All").click()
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


def start_daemon(port, store, log, extra=None):
    """A daemon of the check. Its log says why the processes of a shell stay."""
    exe = REPO_ROOT / "target" / "debug" / ("ralphy.exe" if os.name == "nt" else "ralphy")
    return subprocess.Popen(
        [str(exe), "daemon", "--port", str(port)],
        env=dict(scratch_env(store), RUST_LOG="info", **(extra or {})),
        stdin=subprocess.DEVNULL, stdout=log, stderr=log,
    )


def ready(page):
    page.wait_for_selector("[x-data]", timeout=15000)
    # The scratch daemon sees the operator's own daemon as another account.
    page.add_style_tag(content=".neighbor-bar { display: none !important; }")


def run_list(page, made, in_wsl, has_wslc):
    scenario_open(page)
    scenario_groups(page)
    scenario_live(page, made)
    if has_wslc:
        scenario_wslc(page, in_wsl)
    scenario_filters(page)
    scenario_off(page)


def run_detail(browser, page, base, has_wslc, port):
    def back(shown_page):
        ready(shown_page)
        shown_page.locator('.rail button[title="Containers"]').click()
        shown_page.locator(".container-row").first.wait_for(state="visible", timeout=30000)

    back(page)
    detail.scenario_detail(page, check, SHOTS)
    detail.scenario_operations(page, check, SHOTS)
    shot = lambda name: page.screenshot(path=str(SHOTS / f"containers-{name}.png"))  # noqa: E731
    detail.scenario_errors(page, check, port, shot)
    detail.scenario_no_shell(page, check, SHOTS)
    page.locator('.rail button[title="Containers"]').click()
    detail.scenario_shell(page, check, SHOTS, ("docker", "ralphy-check-api"), back)
    detail.scenario_two_shells(page, check, ("docker", "ralphy-check-api"))
    page.locator('.rail button[title="Containers"]').click()
    detail.scenario_closed_at_once(page, check, "ralphy-check-api")
    detail.scenario_exit(page, check, SHOTS, "ralphy-check-api")
    if has_wslc:
        page.locator('.rail button[title="Containers"]').click()
        detail.scenario_shell(page, check, SHOTS, ("wslc", "ralphy-check-wsl"), back)
        detail.scenario_two_shells(page, check, ("wslc", "ralphy-check-wsl"))
        page.locator('.rail button[title="Containers"]').click()
    detail.scenario_phone(browser, base, check, SHOTS, ready, port)


def run_tabs(browser, page, base, has_wslc, store):
    def open_tab(shown_page):
        shown_page.goto(base)
        ready(shown_page)
        shown_page.locator('.rail button[title^="Containers"]').click()
        shown_page.locator(".container-row").first.wait_for(state="visible", timeout=30000)

    open_tab(page)
    tabs.run(page, check, SHOTS, store)
    if has_wslc:
        tabs.run_wslc(page, check, SHOTS)
    context = browser.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True)
    phone = context.new_page()
    open_tab(phone)
    tabs.run(phone, check, SHOTS, store, "phone-")
    context.close()


def run_lists(browser, page, base):
    def open_tab(shown_page):
        shown_page.goto(base)
        ready(shown_page)
        shown_page.locator('.rail button[title^="Containers"]').click()
        shown_page.locator(".containers-lists").wait_for(state="visible", timeout=30000)

    open_tab(page)
    lists.run(page, check, SHOTS, docker)
    dialogs.run(page, check, SHOTS)
    context = browser.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True)
    phone = context.new_page()
    open_tab(phone)
    lists.run_phone(phone, check, SHOTS)
    dialogs.run(phone, check, SHOTS, "phone-")
    context.close()


def held():
    """What Docker holds, to compare after the check."""
    asked = (("ps", "-aq"), ("images", "-q"), ("volume", "ls", "-q"), ("network", "ls", "-q"))
    return [sorted(docker(*args).split()) for args in asked]


def run_hosts(browser, base, store):
    source = REPO_ROOT / "crates" / "ralphy-daemon" / "src" / "peer.rs"
    version = re.search(r"pub const PEER_PROTOCOL_VERSION: u32 = (\d+);", source.read_text(encoding="utf-8"))
    tools = {
        "start_daemon": start_daemon, "stop": stop, "wait_listening": wait_listening,
        "free_port": free_port, "ready": ready, "errors_of": errors_of, "protocol": int(version.group(1)),
    }
    hosts.run(browser, base, store, check, SHOTS, tools)


def main(only):
    build()
    SHOTS.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1426_store_")
    baptize(store)
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    made = []
    in_wsl = []
    has_wslc = shutil.which("wslc") is not None
    daemon = None
    log = open(Path(store) / "daemon.log", "w+", encoding="utf-8", errors="replace")
    objects = tabs.Objects(docker, labels, IMAGE)
    before = held()
    try:
        make_containers(made)
        detail.make_web(docker, labels, IMAGE, PROJECT, made)
        used = str(free_port())
        detail.make_failing(docker, labels, IMAGE, used, made)
        if has_wslc:
            start_one("wslc", "ralphy-check-wsl", in_wsl)
        if only in ("", "tabs", "lists"):
            objects.make(store)
        if only in ("", "lists"):
            lists.make_spares(objects)
        daemon = start_daemon(port, store, log)
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            page_errors = errors_of(page)
            page.goto(base)
            ready(page)
            if only in ("", "list"):
                run_list(page, made, in_wsl, has_wslc)
            if only in ("", "detail"):
                run_detail(browser, page, base, has_wslc, used)
            if only in ("", "tabs"):
                run_tabs(browser, page, base, has_wslc, store)
            if only in ("", "lists"):
                run_lists(browser, page, base)
            # The page asks `/api/setup`, which a named daemon answers with 401.
            errors = [e for e in page_errors if "401" not in e]
            check("e the page logs no error", not errors, str(errors))
            page.close()
            if only in ("", "hosts"):
                run_hosts(browser, base, store)
            browser.close()
    finally:
        if daemon is not None:
            stop(daemon)
        remove_containers("docker", made)
        remove_containers("wslc", in_wsl)
        objects.remove()
        after = held()
        changed = [sorted(set(a) ^ set(b)) for a, b in zip(before, after)]
        check("z Docker holds what it held before", before == after, str(changed))
        if not all(results):
            log.seek(0)
            print("".join(line for line in log if " WARN " in line or "ERROR" in line))
        log.close()
    print(f"{sum(results)}/{len(results)} checks passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    os.environ.pop("CARGO_TARGET_DIR", None)
    sys.exit(main(sys.argv[1] if len(sys.argv) > 1 else ""))
