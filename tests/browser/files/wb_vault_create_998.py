"""Browser check of the vault modal: create a vault, restart the daemon, see it open.

In Chromium, over a REAL daemon:

  1. the vault button of the FILES bar opens the vault modal, which offers to
     create a vault and shows the two warnings;
  2. Create stays disabled for two different passwords, and a matching pair
     creates `.ralphy.vault` in the checkout; the modal then shows the open,
     empty vault;
  3. "Add the line" writes `.ralphy.vault binary` into `.gitattributes`;
  4. after the daemon restarts on the same store, the modal shows the vault
     open, with no password asked;
  5. no file of the daemon's store holds the password.

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` on a free port, so the
operator's own daemon is untouched. It is stopped by its own subprocess handle,
never by name. A screenshot of the create form goes to `.ralphy/screenshots/`.

Requires `playwright` (`pip install playwright`, then `playwright install chromium`).
Run: python tests/browser/files/wb_vault_create_998.py   (exit 0 = all pass)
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

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
EXE = os.path.join(REPO_ROOT, "target", "debug", "ralphy.exe" if os.name == "nt" else "ralphy")
SHOTS = os.path.join(REPO_ROOT, ".ralphy", "screenshots")
SH = "Alpine.$data(document.querySelector('[x-data]'))"
PASSWORD = "correct-horse-vault-browser-998"
VAULT_BUTTON = ".files-pane .head-act:has(svg[data-lucide='vault'])"
MODAL = ".vault-modal"
EXPECTED = 8

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def make_fixture_repo():
    d = tempfile.mkdtemp(prefix="wbvault_repo_")
    (Path(d) / ".gitignore").write_text(".ralphy/\n", encoding="utf-8")
    (Path(d) / "README.md").write_text("vault fixture\n", encoding="utf-8")
    for args in (
        ["git", "init"],
        ["git", "config", "user.email", "wbvault@example.com"],
        ["git", "config", "user.name", "wbvault"],
        ["git", "add", "-A"],
        ["git", "commit", "-m", "fixture"],
    ):
        subprocess.run(args, cwd=d, check=True, capture_output=True)
    return d


def register_fixture(daemon_dir, fixture_dir):
    env = dict(os.environ, RALPHY_DAEMON_DIR=daemon_dir)
    out = subprocess.run(
        [EXE, "daemon", "add", fixture_dir], env=env, check=True, capture_output=True, encoding="utf-8"
    )
    return out.stdout.strip().split("registered ", 1)[1].split(" →")[0].strip()


def wait_listening(base, timeout=25):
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
        proc.wait(timeout=5)


def launch(daemon_dir, port):
    empty = tempfile.mkdtemp(prefix="wbvault_empty_")
    env = dict(
        os.environ,
        RALPHY_DAEMON_DIR=daemon_dir,
        RALPHY_USAGE_DIR=empty,
        RALPHY_CLAUDE_PROJECTS_DIR=empty,
        RALPHY_CODEX_DIR=empty,
        RALPHY_OPENCODE_DB=os.path.join(empty, "none.db"),
        RALPHY_KIMI_DIR=empty,
        RALPHY_KIMI_CODE_DIR=empty,
    )
    proc = subprocess.Popen(
        [EXE, "daemon", "--port", str(port)], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    )
    base = f"http://127.0.0.1:{port}/"
    if not wait_listening(base):
        stop(proc)
        raise RuntimeError(f"the daemon did not listen on {port}")
    return proc, base


def open_vault_modal(page, base, slug):
    page.goto(base)
    page.wait_for_selector("[x-data]", timeout=15000)
    page.wait_for_function("() => Alpine.store('projects').projects.length === 1", timeout=15000)
    page.evaluate(f"(s) => {{ if (Alpine.store('projects').openSlug !== s) {SH}.toggle(s); }}", arg=slug)
    page.click(VAULT_BUTTON, timeout=15000)
    page.wait_for_selector(MODAL, state="visible", timeout=15000)


def create_and_open(page, base, slug, repo):
    open_vault_modal(page, base, slug)
    page.wait_for_selector(".vault-create", state="visible", timeout=15000)
    os.makedirs(SHOTS, exist_ok=True)
    shot = os.path.join(SHOTS, "wb_vault_create_998.png")
    page.locator(MODAL).screenshot(path=shot)
    print(f"  screenshot: {shot}", flush=True)
    text = page.inner_text(".vault-create")
    check(
        "the create form shows the two warnings",
        "you lose the content of the vault" in text and "try passwords on it without limit" in text,
    )
    fields = page.locator(".vault-create input[type=password]")
    check("the create form has two password fields", fields.count() == 2, f"count={fields.count()}")
    create = page.locator(f"{MODAL} .modal-foot .btn.accent", has_text="Create")
    fields.nth(0).fill(PASSWORD)
    fields.nth(1).fill(PASSWORD + "x")
    check("Create is disabled for two different passwords", create.is_disabled())
    fields.nth(1).fill(PASSWORD)
    create.click()
    page.wait_for_selector(".vault-list", state="visible", timeout=15000)
    check("a new vault shows open and empty", page.is_visible(".vault-empty"))
    check("the vault file is in the checkout", (Path(repo) / ".ralphy.vault").is_file())
    page.wait_for_selector(".vault-attributes", state="visible", timeout=15000)
    page.click(".vault-attributes .btn")
    page.wait_for_selector(".vault-attributes", state="hidden", timeout=15000)
    attributes = (Path(repo) / ".gitattributes").read_text(encoding="utf-8")
    check("Add the line writes the binary line", ".ralphy.vault binary" in attributes.splitlines())


def store_leaks(daemon_dir):
    hits = []
    for f in Path(daemon_dir).rglob("*"):
        if f.is_file() and PASSWORD.encode() in f.read_bytes():
            hits.append(str(f))
    return hits


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    daemon_dir = tempfile.mkdtemp(prefix="wbvault_store_")
    repo = make_fixture_repo()
    slug = register_fixture(daemon_dir, repo)
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        proc, base = launch(daemon_dir, free_port())
        try:
            create_and_open(browser.new_context().new_page(), base, slug, repo)
        finally:
            stop(proc)
        proc, base = launch(daemon_dir, free_port())
        try:
            page = browser.new_context().new_page()
            open_vault_modal(page, base, slug)
            page.wait_for_selector(".vault-list", state="visible", timeout=15000)
            check("after a restart the vault shows open", not page.is_visible(".vault-open"))
        finally:
            stop(proc)
        browser.close()
    leaks = store_leaks(daemon_dir)
    check("no file of the store holds the password", not leaks, f"{leaks}")
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    sys.exit(0 if len(results) == EXPECTED and all(results) else 1)


if __name__ == "__main__":
    main()
