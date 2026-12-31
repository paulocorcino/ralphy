"""Browser check: Settings → Cloud storage → Restore lists the cloud copies and installs one.

One Playwright pass over a REAL daemon on a SCRATCH `RALPHY_DAEMON_DIR`, on a
port this script finds free. A test build has no Google client, so the
`/api/cloud-storage` routes are answered by `page.route` with the shapes of
the shared replies in `ui-tests/fixtures/api-cloud-storage*.json`, except
`/targets`, which the daemon answers. Nothing reaches Google.

The section shows "Restore a cloud copy…"; the list shows the copy with its
origin host and newest date; Choose shows its versions and the project as
the target; Install asks first, naming the target folder and the backup;
the confirmation posts the install, and the list says where it went.
Screenshots: .ralphy/screenshots/1330-cloud-restore-confirm.png and
1330-cloud-restore-installed.png.

The daemon is stopped by its own subprocess handle, never by name.
Run: python tests/browser/cloud/wb_cloud_restore_1330.py   (exit 0 = all pass)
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
    d = tempfile.mkdtemp(prefix="wb1330_repo_")
    (Path(d) / "README.md").write_text("# fixture\n", encoding="utf-8")
    for args in (
        ["git", "init"],
        ["git", "config", "user.email", "wb1330@example.com"],
        ["git", "config", "user.name", "wb1330"],
        ["git", "add", "-A"],
        ["git", "commit", "-m", "fixture"],
    ):
        subprocess.run(args, cwd=d, check=True, capture_output=True)
    return d


def scratch_env(daemon_dir):
    empty = tempfile.mkdtemp(prefix="wb1330_empty_")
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
    """A connected daemon with one cloud copy; an install answers the shared reply."""

    def __init__(self, folder):
        self.copies = fixture("api-cloud-storage-copies")
        version = self.copies["copies"][0]["versions"][0]
        version["created"] = "2026-12-13T10:00:00Z"
        version["size"] = 1024
        self.installed = {"installed": str(Path(folder) / ".ralphy.vault"), "backup": None}
        self.posted = []

    def answer(self, route):
        req = route.request
        if req.url.endswith("/targets"):
            # The daemon lists its own projects with no account.
            route.continue_()
            return
        if req.url.endswith("/copies"):
            body = self.copies
        elif req.url.endswith("/install"):
            self.posted.append(json.loads(req.post_data or "{}"))
            body = self.installed
        else:
            body = fixture("api-cloud-storage")
        route.fulfill(status=200, content_type="application/json", body=json.dumps(body))


def open_section(page):
    page.evaluate("() => window.dispatchEvent(new CustomEvent('workbench:settings-open'))")
    page.locator(".settings-navitem", has_text="Cloud storage").click()
    page.locator(".cloud-storage").wait_for(state="visible", timeout=10000)


def run(page, cloud, folder):
    page.get_by_role("button", name="Restore a cloud copy…").click()
    modal = page.locator(".cloud-restore-modal")
    row = modal.locator(".cloud-copy").first
    row.wait_for(state="visible", timeout=10000)
    text = row.inner_text()
    check("the list shows the copy's folder", "source" in text, repr(text))
    check("the list shows its origin host and newest date", "From Host-A, newest 13/12/2026, 10:00" in text, repr(text))
    row.get_by_role("button", name="Choose").click()
    version = modal.locator("#cloud-restore-version option").first
    check("the versions show", "13/12/2026, 10:00" in version.inner_text(), repr(version.inner_text()))
    target = modal.locator("#cloud-restore-target")
    check("the project is the target", Path(folder).name in target.inner_text(), repr(target.inner_text()))
    modal.get_by_role("button", name="Install", exact=True).click()
    confirm = page.locator(".confirm-modal", has_text="Install this cloud copy?")
    confirm.wait_for(state="visible", timeout=10000)
    ctext = confirm.inner_text()
    check("the confirmation names the target folder", Path(folder).name in ctext, repr(ctext))
    check("the confirmation says the vault is kept", "kept as a backup" in ctext)
    page.screenshot(path=str(SHOT_DIR / "1330-cloud-restore-confirm.png"))
    confirm.get_by_role("button", name="Install", exact=True).click()
    done = modal.locator(".sec-note", has_text="Installed in")
    done.wait_for(state="visible", timeout=10000)
    check("the installed message shows", done.is_visible(), repr(done.inner_text()))
    copy = cloud.copies["copies"][0]
    want = {"copy": copy["copy"], "version": copy["versions"][0]["version"]}
    posted = cloud.posted[0] if cloud.posted else {}
    check("the install posted the chosen version", {k: posted.get(k) for k in want} == want, f"{cloud.posted}")
    page.screenshot(path=str(SHOT_DIR / "1330-cloud-restore-installed.png"))


def main():
    SHOT_DIR.mkdir(parents=True, exist_ok=True)
    build()
    daemon_dir = tempfile.mkdtemp(prefix="wb1330_daemon_")
    env = scratch_env(daemon_dir)
    first_page.name_daemon(EXE, env)
    folder = make_fixture_repo()
    subprocess.run([str(EXE), "daemon", "add", folder], env=env, check=True, capture_output=True)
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
            page = browser.new_context(
                viewport={"width": 1400, "height": 900}, locale="en-GB", timezone_id="UTC"
            ).new_page()
            cloud = FakeCloud(folder)
            page.route(lambda url: "/api/cloud-storage" in url, cloud.answer)
            page.goto(base)
            page.wait_for_selector("[x-data]", timeout=10000)
            page.add_style_tag(content=".neighbor-bar { display: none !important; }")
            open_section(page)
            run(page, cloud, folder)
            browser.close()
    finally:
        stop(proc)
    ok = all(results) and len(results) == 8
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    if ok:
        print("PASS Restore lists the cloud copies and installs one", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
