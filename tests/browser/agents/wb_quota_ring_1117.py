"""Browser check: the plan quota ring of the Consoles menu opens the details, never a console.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, on a
port this script finds free. `/api/quota` is answered by the shared reply
`ui-tests/fixtures/api-quota.json` through `page.route`, so the daemon never
reads a quota. As a second guard, the daemon's `ralphy` children are the
`command_test_child` stand-in and every agent launch is the
`session_test_child`, so no vendor CLI runs. `WBConsole.open` is replaced by a
recorder, so a row click opens no session.

At desktop and phone width: a click on the codex ring shows the details and
opens no console; at desktop, a click on the rest of the codex row opens one.
Screenshots: .ralphy/screenshots/1117-quota-ring-desktop.png and
1117-quota-ring-phone.png.

The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/agents/wb_quota_ring_1117.py   (exit 0 = all pass)
"""

import json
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
WIN = os.name == "nt"
DEBUG = REPO_ROOT / "target" / "debug"
EXE = DEBUG / ("ralphy.exe" if WIN else "ralphy")
SESSION_CHILD = DEBUG / ("session_test_child.exe" if WIN else "session_test_child")
COMMAND_CHILD = DEBUG / ("command_test_child.exe" if WIN else "command_test_child")
FIXTURE = REPO_ROOT / "crates" / "ralphy-daemon" / "ui-tests" / "fixtures" / "api-quota.json"
SHOT_DIR = REPO_ROOT / ".ralphy" / "screenshots"
MENU_DATA = "Alpine.$data(document.querySelector('[x-data=\"wbConsoleMenu\"]'))"
CODEX_ROW = ".console-menu .console-choice:has(.quota-ring:visible)"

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
    subprocess.run(["cargo", "build", "-p", "ralphy-daemon", "--bins"], cwd=REPO_ROOT, check=True)


def make_fixture_repo():
    d = tempfile.mkdtemp(prefix="wb1117_repo_")
    (Path(d) / "README.md").write_text("# fixture\n", encoding="utf-8")
    for args in (
        ["git", "init"],
        ["git", "config", "user.email", "wb1117@example.com"],
        ["git", "config", "user.name", "wb1117"],
        ["git", "add", "-A"],
        ["git", "commit", "-m", "fixture"],
    ):
        subprocess.run(args, cwd=d, check=True, capture_output=True)
    return d


def scratch_env(daemon_dir):
    empty = tempfile.mkdtemp(prefix="wb1117_empty_")
    return dict(
        os.environ,
        RALPHY_DAEMON_DIR=daemon_dir,
        RALPHY_DAEMON_AGENT_OVERRIDE=str(SESSION_CHILD),
        RALPHY_EXE_OVERRIDE=str(COMMAND_CHILD),
        RALPHY_USAGE_DIR=empty,
        RALPHY_CLAUDE_PROJECTS_DIR=empty,
        RALPHY_CODEX_DIR=empty,
        RALPHY_OPENCODE_DB=os.path.join(empty, "none.db"),
        RALPHY_KIMI_DIR=empty,
        RALPHY_KIMI_CODE_DIR=empty,
    )


def register(env, repo_dir):
    out = subprocess.run(
        [str(EXE), "daemon", "add", repo_dir], env=env, check=True, capture_output=True, encoding="utf-8"
    )
    return out.stdout.strip().split("registered ", 1)[1].split(" →", 1)[0].strip()


def open_page(browser, base, slug, viewport, quota_body, asked):
    page = browser.new_context(viewport=viewport).new_page()

    def answer(route):
        asked.append(route.request.url)
        route.fulfill(status=200, content_type="application/json", body=quota_body)

    page.route(lambda url: "/api/quota" in url, answer)
    page.goto(base)
    page.wait_for_selector("[x-data]", timeout=10000)
    # The scratch daemon sees the operator's own daemon as another account; its
    # notice would cover the menu in the screenshots.
    page.add_style_tag(content=".neighbor-bar { display: none !important; }")
    page.wait_for_function("() => Alpine.store('projects').roster.length > 0", timeout=10000)
    page.evaluate(f"() => Alpine.store('projects').followOpen({json.dumps(slug)})")
    page.evaluate(
        "() => { window.__opened = []; WBConsole.open = (o) => { window.__opened.push(o); }; }"
    )
    return page


def open_menu(page):
    page.evaluate(f"() => {{ {MENU_DATA}.showProjectsView(); {MENU_DATA}.agentMenu = true; }}")
    page.locator(".console-menu .quota-ring:visible").first.wait_for(timeout=10000)


def ring_opens_details(page, width_name):
    ring = page.locator(f"{CODEX_ROW} .quota-ring")
    check(f"{width_name}: the codex ring shows the weekly percent", ring.locator(".quota-num").inner_text() == "40")
    ring.click()
    details = page.locator(f"{CODEX_ROW} .quota-details")
    details.wait_for(state="visible", timeout=5000)
    text = details.inner_text()
    check(f"{width_name}: the details list the limits and the age", "Weekly" in text and "40%" in text and "Read" in text, repr(text))
    opened = page.evaluate("() => window.__opened")
    check(f"{width_name}: the ring opened no console", opened == [], f"got={opened}")
    check(f"{width_name}: the menu stays open", page.evaluate(f"() => {MENU_DATA}.agentMenu") is True)
    ring_box = ring.bounding_box()
    details_box = details.bounding_box()
    check(f"{width_name}: the details open below the row", details_box["y"] >= ring_box["y"] + ring_box["height"] - 1)


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    build()
    quota_body = FIXTURE.read_text(encoding="utf-8")
    daemon_dir = tempfile.mkdtemp(prefix="wb1117_daemon_")
    env = scratch_env(daemon_dir)
    slug = register(env, make_fixture_repo())
    port = free_port()
    base = f"http://127.0.0.1:{port}/"
    proc = subprocess.Popen(
        [str(EXE), "daemon", "--port", str(port)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    )
    try:
        if not wait_listening(base):
            check(f"daemon listening on {port}", False)
            sys.exit(1)
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            asked = []
            page = open_page(browser, base, slug, {"width": 1400, "height": 900}, quota_body, asked)
            open_menu(page)
            check("the page asked for the quota of the open project", any("repo=" in u for u in asked), f"{asked}")
            ring_opens_details(page, "desktop")
            page.screenshot(path=str(SHOT_DIR / "1117-quota-ring-desktop.png"))
            page.locator(f"{CODEX_ROW} .dropdown-item").click()
            opened = page.evaluate("() => window.__opened")
            check(
                "desktop: a click on the rest of the row opens a console",
                [o.get("agent") for o in opened] == ["codex"],
                f"got={opened}",
            )

            phone = open_page(browser, base, slug, {"width": 390, "height": 844}, quota_body, [])
            open_menu(phone)
            ring_opens_details(phone, "phone")
            phone.screenshot(path=str(SHOT_DIR / "1117-quota-ring-phone.png"))
            browser.close()
    finally:
        stop(proc)
    ok = all(results) and len(results) == 12
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    if ok:
        print("PASS the ring opens the details, not a console", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
