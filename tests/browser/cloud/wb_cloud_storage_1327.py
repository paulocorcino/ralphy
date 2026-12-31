"""Browser check: Settings → Cloud storage goes from Connect to the code to the account.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, on a
port this script finds free. A test build has no Google client, so the three
`/api/cloud-storage` routes are answered by `page.route` with the shapes of
the shared replies in `ui-tests/fixtures/api-cloud-storage*.json`. Nothing
reaches Google: `window.open` is replaced by a recorder, and the verification
URL is `example.test`.

The section shows Connect; a click shows the code, its QR code and the copy
button; the copy button copies the code and opens the page; the next read
of the state (every 5 s) shows the account and Disconnect.
Screenshots: .ralphy/screenshots/1327-cloud-storage-code.png and
1327-cloud-storage-connected.png.

The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/cloud/wb_cloud_storage_1327.py   (exit 0 = all pass)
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

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import first_page  # noqa: E402

sys.stdout.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parents[3]
WIN = os.name == "nt"
DEBUG = REPO_ROOT / "target" / "debug"
EXE = DEBUG / ("ralphy.exe" if WIN else "ralphy")
SESSION_CHILD = DEBUG / ("session_test_child.exe" if WIN else "session_test_child")
COMMAND_CHILD = DEBUG / ("command_test_child.exe" if WIN else "command_test_child")
FIXTURES = REPO_ROOT / "crates" / "ralphy-daemon" / "ui-tests" / "fixtures"
SHOT_DIR = REPO_ROOT / ".ralphy" / "screenshots"
SECTION = ".cloud-storage"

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
    d = tempfile.mkdtemp(prefix="wb1327_repo_")
    (Path(d) / "README.md").write_text("# fixture\n", encoding="utf-8")
    for args in (
        ["git", "init"],
        ["git", "config", "user.email", "wb1327@example.com"],
        ["git", "config", "user.name", "wb1327"],
        ["git", "add", "-A"],
        ["git", "commit", "-m", "fixture"],
    ):
        subprocess.run(args, cwd=d, check=True, capture_output=True)
    return d


def scratch_env(daemon_dir):
    empty = tempfile.mkdtemp(prefix="wb1327_empty_")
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


def fixture(name):
    return json.loads((FIXTURES / f"{name}.json").read_text(encoding="utf-8"))


class FakeCloud:
    """The three routes, as a daemon whose code is entered after one read."""

    def __init__(self):
        self.connected = fixture("api-cloud-storage")
        self.waiting = fixture("api-cloud-storage-connect")
        self.state = {"state": "disconnected"}
        self.asked = []
        self.reads_while_waiting = 0

    def reply(self):
        return {"local": {"provider": "google-drive", "connection": self.state}, "peers": []}

    def answer(self, route):
        req = route.request
        self.asked.append(f"{req.method} {req.url.split('/api/', 1)[1]}")
        if req.method == "POST" and req.url.endswith("/connect"):
            self.state = self.waiting
            body = self.state
        elif self.state.get("state") == "waiting":
            self.reads_while_waiting += 1
            body = self.reply()
            # The operator enters the code before the second read.
            self.state = self.connected["local"]["connection"]
        else:
            body = self.reply()
        route.fulfill(status=200, content_type="application/json", body=json.dumps(body))


def open_section(page):
    page.evaluate("() => window.dispatchEvent(new CustomEvent('workbench:settings-open'))")
    page.locator(".settings-navitem", has_text="Cloud storage").click()
    page.locator(SECTION).wait_for(state="visible", timeout=10000)


def run(page, cloud):
    section = page.locator(SECTION)
    connect = section.get_by_role("button", name="Connect Google Drive", exact=True)
    connect.wait_for(state="visible", timeout=10000)
    check("the section offers Connect Google Drive", connect.is_visible())
    connect.click()
    code = section.locator(".cloud-code").first
    code.wait_for(state="visible", timeout=10000)
    check("the code shows in large type", code.inner_text() == "ABCD-EFGH", repr(code.inner_text()))
    check("the QR code of the Google page shows", section.locator(".totp-qr svg").first.is_visible())
    page.screenshot(path=str(SHOT_DIR / "1327-cloud-storage-code.png"))
    section.get_by_role("button", name="Copy code and open Google").first.click()
    page.wait_for_function("() => window.__opened.length > 0", timeout=5000)
    opened = page.evaluate("() => window.__opened")
    check("the copy button opens the Google page", opened == ["https://example.test/device"], f"{opened}")
    copied = page.evaluate("() => navigator.clipboard.readText()")
    check("the copy button copies the code", copied == "ABCD-EFGH", repr(copied))
    name = cloud.connected["local"]["connection"]["account"]
    account = section.locator(".help-text", has_text=f"Account: {name}").first
    account.wait_for(state="visible", timeout=15000)
    check("the section shows the account once the code is entered", account.is_visible())
    check("the section offers Disconnect", section.get_by_role("button", name="Disconnect").is_visible())
    check("the code is gone once connected", not code.is_visible())
    check("the section read the state while the code waited", cloud.reads_while_waiting >= 1, f"{cloud.asked}")
    page.screenshot(path=str(SHOT_DIR / "1327-cloud-storage-connected.png"))


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    build()
    daemon_dir = tempfile.mkdtemp(prefix="wb1327_daemon_")
    env = scratch_env(daemon_dir)
    first_page.name_daemon(EXE, env)
    subprocess.run([str(EXE), "daemon", "add", make_fixture_repo()], env=env, check=True, capture_output=True)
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
            context = browser.new_context(viewport={"width": 1400, "height": 900})
            context.grant_permissions(["clipboard-read", "clipboard-write"], origin=base.rstrip("/"))
            page = context.new_page()
            cloud = FakeCloud()
            page.route(lambda url: "/api/cloud-storage" in url, cloud.answer)
            page.goto(base)
            page.wait_for_selector("[x-data]", timeout=10000)
            page.add_style_tag(content=".neighbor-bar { display: none !important; }")
            page.evaluate("() => { window.__opened = []; window.open = (u) => { window.__opened.push(u); }; }")
            open_section(page)
            run(page, cloud)
            browser.close()
    finally:
        stop(proc)
    ok = all(results) and len(results) == 9
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    if ok:
        print("PASS Settings, Cloud storage goes from Connect to the code to the account", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
