"""Browser check: the Resources tab of this machine, and its detached popup.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, on a
port this script finds free. No project is registered: the header of this
daemon still shows its meter.

Scenario a  the header meter opens the load summary, and Expand opens the
            Resources tab with Performance: CPU, memory and the devices
Scenario b  Detach moves the tab to a popup window at `resources?daemon=local`
            with the same view
Scenario c  the popup shows the same tab with no Detach, and holds its own
            socket to the daemon
Scenario d  the popup keeps receiving frames while the main window is used
Scenario e  Expand brings the window to the front, a reload of the window keeps
            its view, and closing it brings the tab back with that view
Scenario f  neither page logs an error (a CSP refusal shows up here)

Screenshots, to compare with docs/design-system/resources/03-performance.png
and 07-detached.png: .ralphy/screenshots/1455-03-performance.png and
1455-07-detached.png.

The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/resources/wb_resources_popup_1455.py   (exit 0 = all pass)
"""

import os
import socket
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.stdout.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parents[3]
EXE = REPO_ROOT / "target" / "debug" / ("ralphy.exe" if os.name == "nt" else "ralphy")
SHOT_DIR = REPO_ROOT / ".ralphy" / "screenshots"
RESOURCES = "Alpine.$data(document.querySelector('.resources-tab'))"

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def free_port():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_listening(base, timeout=30):
    deadline = time.time() + timeout
    while time.time() < deadline:
        try:
            urllib.request.urlopen(base, timeout=1)
            return True
        except Exception:
            time.sleep(0.3)
    return False


def stop(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except Exception:
        proc.kill()


def build():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") == "1":
        return
    subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)


def scratch_env(daemon_dir):
    empty = tempfile.mkdtemp(prefix="wb1455_empty_")
    return dict(
        os.environ,
        RALPHY_DAEMON_DIR=daemon_dir,
        RALPHY_USAGE_DIR=empty,
        RALPHY_CLAUDE_PROJECTS_DIR=empty,
        RALPHY_CODEX_DIR=empty,
        RALPHY_OPENCODE_DB=os.path.join(empty, "none.db"),
        RALPHY_KIMI_DIR=empty,
        RALPHY_KIMI_CODE_DIR=empty,
    )


def baptize(store):
    """A named daemon: an unnamed one shows the first-run setup over the page."""
    (Path(store) / "daemon.toml").write_text(
        'id = "01JRESRCES0000000000000000"\nname = "wb1455"\navatar = "🐙"\n',
        encoding="utf-8",
    )


def start_daemon(port, store):
    return subprocess.Popen(
        [str(EXE), "daemon", "--port", str(port)],
        env=scratch_env(store),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def errors_of(page):
    seen = []
    page.on("console", lambda m: seen.append(m.text) if m.type == "error" else None)
    page.on("pageerror", lambda e: seen.append(str(e)))
    page.on("response", lambda r: seen.append(f"{r.status} {r.url}") if r.status >= 400 else None)
    return seen


def open_resources(page, base):
    page.goto(base)
    page.wait_for_selector("[x-data]", timeout=15000)
    # The scratch daemon sees the operator's own daemon as another account.
    page.add_style_tag(content=".neighbor-bar { display: none !important; }")
    meter = page.locator(".machine-meter").first
    meter.wait_for(state="visible", timeout=15000)
    meter.click()
    page.locator(".machine-summary-expand").first.click()
    page.wait_for_selector(".resources-tab .resources-item", timeout=15000)


def item_names(page):
    return page.locator(".resources-tab .resources-item-name").all_inner_texts()


def scenario_tab(page):
    names = item_names(page)
    check("a the tab lists CPU and memory first", names[:2] == ["CPU", "Memory"], str(names))
    # The devices come with the first `performance` frame.
    page.wait_for_function(
        f"() => {RESOURCES}.items().length > 2", timeout=15000
    )
    check("a the devices follow", len(item_names(page)) > 2, str(item_names(page)))
    page.wait_for_timeout(3000)
    page.screenshot(path=str(SHOT_DIR / "1455-03-performance.png"))


def scenario_detach(context, page, base):
    detach = page.locator(".resources-detach")
    check("b Detach shows in the main window", detach.is_visible())
    sockets = []
    frames = []

    def watch(popup):
        def on_socket(ws):
            sockets.append(ws.url)
            ws.on("framereceived", lambda _f: frames.append(time.time()))

        popup.on("websocket", on_socket)

    context.on("page", watch)
    with context.expect_page() as popup_info:
        detach.click()
    popup = popup_info.value
    popup_errors = errors_of(popup)
    popup.wait_for_load_state()
    check("b the popup opens at resources?daemon=local", popup.url.startswith(f"{base}resources?daemon=local&"), popup.url)
    check("b the tab left the main window", tab_ids(page) == ["consoles"], str(tab_ids(page)))
    check("b the consoles are active", page.evaluate("() => Alpine.store('tabs').active") == "consoles")
    return popup, popup_errors, sockets, frames


def tab_ids(page):
    return page.evaluate("() => Alpine.store('tabs').tabs.map((t) => t.id)")


def scenario_popup(popup, sockets):
    popup.wait_for_selector(".resources-tab .resources-item", timeout=15000)
    popup.wait_for_function(f"() => {RESOURCES}.items().length > 2", timeout=15000)
    names = item_names(popup)
    check("c the popup shows the same list", names[:2] == ["CPU", "Memory"] and len(names) > 2, str(names))
    check("c the popup has no Detach", not popup.locator(".resources-detach").is_visible())
    check("c the popup holds its own socket", len(sockets) >= 1, str(sockets))
    popup.wait_for_timeout(3000)
    popup.screenshot(path=str(SHOT_DIR / "1455-07-detached.png"))


def scenario_updates(page, popup, frames):
    page.bring_to_front()
    before = len(frames)
    page.wait_for_timeout(5000)
    check("d the popup keeps receiving frames", len(frames) - before >= 3, f"{len(frames) - before} frames in 5 s")
    shown = popup.evaluate(f"() => {RESOURCES}.items().length")
    check("d the popup still shows its list", shown > 2, str(shown))


def scenario_home(context, page, popup):
    popup.get_by_role("tab", name="Ports").click()
    page.locator(".machine-summary-expand").first.click()
    page.wait_for_timeout(700)
    check("e Expand opens no second copy", tab_ids(page) == ["consoles"] and len(context.pages) == 2, str(tab_ids(page)))
    popup.reload()
    popup.wait_for_selector(".resources-ports .ports-row", timeout=15000)
    page.wait_for_timeout(1200)
    check("e a reload of the window keeps its view and brings no tab back", tab_ids(page) == ["consoles"])
    popup.close()
    page.wait_for_timeout(1200)
    check("e closing the window brings the tab back", tab_ids(page) == ["consoles", "resources:local"], str(tab_ids(page)))
    check("e the active tab stays", page.evaluate("() => Alpine.store('tabs').active") == "consoles")
    page.evaluate("() => Alpine.store('tabs').activate('resources:local')")
    check("e with the last view of the window", page.evaluate(f"() => {RESOURCES}.portsOn()"))
    page.evaluate("() => { window.open = () => null; }")
    page.locator(".resources-detach").click()
    page.wait_for_timeout(300)
    check("e a refused window leaves the tab", "resources:local" in tab_ids(page), str(tab_ids(page)))


def main():
    build()
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    store = tempfile.mkdtemp(prefix="wb1455_store_")
    baptize(store)
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    daemon = start_daemon(port, store)
    try:
        if not wait_listening(base):
            check("the daemon answers", False)
            return 1
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            context = browser.new_context(viewport={"width": 1280, "height": 800})
            page = context.new_page()
            page_errors = errors_of(page)
            open_resources(page, base)
            scenario_tab(page)
            popup, popup_errors, sockets, frames = scenario_detach(context, page, base)
            scenario_popup(popup, sockets)
            scenario_updates(page, popup, frames)
            scenario_home(context, page, popup)
            # The desk asks `/api/setup`, which a named daemon answers with 401.
            desk_errors = [e for e in page_errors if "401" not in e]
            check("f the main window logs no other error", not desk_errors, str(desk_errors[:3]))
            check("f the popup logs no error", not popup_errors, str(popup_errors[:3]))
            browser.close()
    finally:
        stop(daemon)
    print(f"{sum(results)}/{len(results)} passed")
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
