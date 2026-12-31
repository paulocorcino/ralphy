"""The setup link opens the setup page at step 1, and Continue renames the
daemon while it runs.

A scratch daemon runs over its own `RALPHY_DAEMON_DIR`, on a port of
7258-7266 that does not answer when the script starts. Its first start names
it and writes the setup code to `<store>/setup-code`. The script builds the
setup link from that file and opens it in Chromium. It checks that step 1
shows the suggested name, then types `kiln` and presses Continue, that step 2
shows, and that `GET /api/identity` answers `kiln` from the same daemon process.

The setup code is a secret: the script never prints it, nor the link, nor an
error text that could hold the link. The daemon's output holds the link, so it
goes to the null device. The daemon is stopped through its own handle, never
by name.

Run: python tests/browser/setup/wb_setup_step1.py   (exit 0 = all pass)
"""

import json
import os
import socket
import subprocess
import sys
import tempfile
import urllib.request

from playwright.sync_api import sync_playwright

sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "security"))
from wb_csp_connect import EXE, REPO_ROOT, scratch_env, stop, wait_listening  # noqa: E402

sys.stdout.reconfigure(encoding="utf-8")

SHOTS = os.path.join(REPO_ROOT, ".ralphy", "screenshots")
results = []


def check(name, ok, detail=""):
    """Record a check. `detail` must never hold the setup code."""
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}".rstrip(), flush=True)


def build():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)


def answers(port):
    with socket.socket() as s:
        s.settimeout(0.3)
        return s.connect_ex(("127.0.0.1", port)) == 0


def free_port():
    for port in range(7258, 7267):
        if not answers(port):
            return port
    sys.exit("FAIL no free port of 7258-7266")


def start_daemon(port, store):
    """A first start over the empty scratch store `store`."""
    return subprocess.Popen(
        [EXE, "daemon", "--port", str(port)],
        env=scratch_env(store),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def setup_link(base, store):
    with open(os.path.join(store, "setup-code"), encoding="utf-8") as f:
        return f"{base}/#setup={f.read().strip()}"


def identity(base):
    with urllib.request.urlopen(base + "/api/identity", timeout=10) as r:
        return json.loads(r.read())


def open_setup(page, link):
    """Open the setup link and wait for step 1. No error text is passed on:
    a navigation error can name the link."""
    try:
        page.goto(link)
        page.wait_for_selector(".setup-page .setup-steps", state="visible", timeout=30000)
        return True
    except Exception as e:  # noqa: BLE001
        print(f"opening the setup link failed: {type(e).__name__}", flush=True)
        return False


def scratch_run(body):
    """Start a scratch daemon, run `body(pw, base, store, daemon)`, stop it."""
    build()
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    store = tempfile.mkdtemp(prefix="wbsetup_")
    daemon = start_daemon(port, store)
    try:
        check("daemon listening", wait_listening(base + "/api/session"))
        with sync_playwright() as pw:
            body(pw, base, store, daemon)
    finally:
        stop(daemon)
    print(f"\n{sum(results)}/{len(results)} checks passed")
    sys.exit(0 if results and all(results) else 1)


def step1(pw, base, store, daemon):
    suggested = identity(base)["name"]
    browser = pw.chromium.launch()
    try:
        page = browser.new_page(viewport={"width": 1200, "height": 800})
        if not open_setup(page, setup_link(base, store)):
            check("the setup link shows step 1", False)
            return
        field = page.locator(".setup-page input.setup-input")
        shown = field.input_value()
        steps = page.locator(".setup-page .setup-steps-text").inner_text()
        check("step 1 shows the suggested name", shown == suggested and "Step 1 of 4" in steps, f"{shown!r} {steps!r}")
        os.makedirs(SHOTS, exist_ok=True)
        page.screenshot(path=os.path.join(SHOTS, "wb_setup_step1.png"))
        field.fill("kiln")
        page.locator(".setup-page button[type=submit]").click()
        page.locator(".setup-page .setup-steps-text", has_text="Step 2 of 4").wait_for(timeout=15000)
        renamed = identity(base)["name"]
        same = daemon.poll() is None
        if renamed == "kiln" and same:
            check("step 1 renames the daemon", True)
        else:
            check("the rename", False, f"name={renamed!r} daemon running={same}")
    finally:
        browser.close()


if __name__ == "__main__":
    scratch_run(step1)
