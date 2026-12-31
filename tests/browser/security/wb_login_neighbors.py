"""The login page lists the other daemons of this computer, and a click opens
the login page of the one chosen.

Two scratch daemons run, each over its own `RALPHY_DAEMON_DIR`, on two ports
of 7258-7266 that do not answer when the script starts. B has a name and an
avatar. Each arms TOTP and require-login through its API, as
`wb_csp_connect.py` does, so its page shows the login. The script checks in
Chromium that A's login page lists B's name, and that a click on it opens a
page on B's port that shows B's login.

The person's own daemon may answer on 7257 and may be listed too: the script
asserts only on its own daemons. Both daemons are stopped through their own
subprocess handles, never by name.

Run: python tests/browser/security/wb_login_neighbors.py   (exit 0 = pass)
"""

import os
import socket
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request

from playwright.sync_api import sync_playwright

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from wb_csp_connect import EXE, REPO_ROOT, Totp, post_form, scratch_env, stop, wait_listening  # noqa: E402

sys.stdout.reconfigure(encoding="utf-8")

B_NAME = "neighborb"
B_AVATAR = "🦉"


def answers(port):
    with socket.socket() as s:
        s.settimeout(0.3)
        return s.connect_ex(("127.0.0.1", port)) == 0


def free_ports():
    found = [p for p in range(7258, 7267) if not answers(p)]
    if len(found) < 2:
        sys.exit(f"FAIL two free ports of 7258-7266 are needed, found {found}")
    return found[0], found[1]


def start(port, daemon_dir):
    return subprocess.Popen(
        [EXE, "daemon", "--port", str(port)],
        env=scratch_env(daemon_dir),
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def arm_login(base):
    totp = Totp(post_form(base, "/api/security/totp/enroll", {})["uri"])
    assert post_form(base, "/api/security/totp/confirm", {"code": totp.fresh()})["confirmed"]
    assert post_form(base, "/api/security/require-login", {"enable": "true"})["ok"]
    try:
        urllib.request.urlopen(base + "/api/repos", timeout=5)
        raise AssertionError(f"{base} answers a request with no session")
    except urllib.error.HTTPError as e:
        assert e.code in (401, 403), e.code


def check_page(pw, a_port, b_port):
    browser = pw.chromium.launch()
    try:
        page = browser.new_page()
        page.goto(f"http://127.0.0.1:{a_port}/")
        page.wait_for_selector(".login-gate .login-card", state="visible", timeout=30000)
        button = page.locator(".login-neighbors .btn")
        button.wait_for(state="visible", timeout=15000)
        assert button.inner_text().strip() == "Another account on this computer", button.inner_text()
        button.click()
        item = page.locator(".login-neighbors .neighbor-item", has_text=B_NAME)
        item.wait_for(state="visible", timeout=5000)
        assert B_AVATAR in item.inner_text(), item.inner_text()
        href = item.get_attribute("href")
        assert href == f"http://127.0.0.1:{b_port}/", href
        item.click()
        page.wait_for_url(f"http://127.0.0.1:{b_port}/", timeout=15000)
        page.wait_for_selector(".login-gate .login-card", state="visible", timeout=30000)
        mark = page.locator(".login-gate .login-mark").inner_text()
        assert B_AVATAR in mark, f"the login on B shows {mark!r}"
    finally:
        browser.close()


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    a_port, b_port = free_ports()
    a_dir = tempfile.mkdtemp(prefix="wbnb_a_")
    b_dir = tempfile.mkdtemp(prefix="wbnb_b_")
    with open(os.path.join(b_dir, "daemon.toml"), "w", encoding="utf-8") as f:
        f.write(f'id = "01J00000000000000000000NBR"\nname = "{B_NAME}"\navatar = "{B_AVATAR}"\n')
    a = b = None
    try:
        b = start(b_port, b_dir)
        a = start(a_port, a_dir)
        for port in (a_port, b_port):
            assert wait_listening(f"http://127.0.0.1:{port}/api/session"), f"no daemon on {port}"
        for port in (a_port, b_port):
            arm_login(f"http://127.0.0.1:{port}")
        with sync_playwright() as pw:
            check_page(pw, a_port, b_port)
    except AssertionError as e:
        print(f"FAIL {e}", flush=True)
        sys.exit(1)
    finally:
        stop(a)
        stop(b)
    print("PASS neighbor listed and the jump opens its login", flush=True)


if __name__ == "__main__":
    main()
