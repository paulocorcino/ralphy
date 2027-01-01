"""Browser check of the vault secrets: add a secret, see its fields masked, Show and Copy.

In Chromium, over a REAL daemon:

  1. the vault modal of an open vault has a "New secret" button, and its form starts with one
     hidden field named `value`;
  2. a secret with a hidden field and a text field is saved, and the list shows it;
  3. the text field shows its value, and the hidden one shows dots, not its value;
  4. Show puts the hidden value on the page, and the close of the modal takes it off again;
  5. Copy puts the hidden value on the clipboard, with no Show.

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` on a free port, so the operator's own daemon
is untouched. It is stopped by its own subprocess handle, never by name. A screenshot of the
list goes to `.ralphy/screenshots/`.

Requires `playwright` (`pip install playwright`, then `playwright install chromium`).
Run: python tests/browser/files/wb_vault_secrets_1001.py   (exit 0 = all pass)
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

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import first_page  # noqa: E402

sys.stdout.reconfigure(encoding="utf-8")

REPO_ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
EXE = os.path.join(REPO_ROOT, "target", "debug", "ralphy.exe" if os.name == "nt" else "ralphy")
SHOTS = os.path.join(REPO_ROOT, ".ralphy", "screenshots")
SH = "Alpine.$data(document.querySelector('[x-data]'))"
PASSWORD = "correct-horse-vault-browser-1001"
HIDDEN = "correct-horse-vault-secret-1001"
VAULT_BUTTON = ".files-pane .head-act:has(svg[data-lucide='vault'])"
MODAL = ".vault-modal"
SECTION = ".vault-secrets"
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
    d = tempfile.mkdtemp(prefix="wbvaultsecrets_repo_")
    (Path(d) / ".gitignore").write_text(".ralphy/\n", encoding="utf-8")
    (Path(d) / "readme.txt").write_text("note\n", encoding="utf-8")
    for args in (
        ["git", "init"],
        ["git", "config", "user.email", "wbvault@example.com"],
        ["git", "config", "user.name", "wbvault"],
        ["git", "add", ".gitignore", "readme.txt"],
        ["git", "commit", "-m", "fixture"],
    ):
        subprocess.run(args, cwd=d, check=True, capture_output=True)
    return d


def register_fixture(daemon_dir, fixture_dir):
    env = dict(os.environ, RALPHY_DAEMON_DIR=daemon_dir)
    first_page.name_daemon(EXE, env)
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
    empty = tempfile.mkdtemp(prefix="wbvaultsecrets_empty_")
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


def open_project(page, base, slug):
    page.goto(base)
    page.wait_for_selector("[x-data]", timeout=15000)
    page.wait_for_function("() => Alpine.store('projects').projects.length === 1", timeout=15000)
    page.evaluate(f"(s) => {{ if (Alpine.store('projects').openSlug !== s) {SH}.toggle(s); }}", arg=slug)
    page.wait_for_selector(".files-pane .head-act", timeout=15000)


def create_vault(page):
    """The vault of the checkout, made through the store as the modal does."""
    made = page.evaluate(
        "async (pw) => { const v = Alpine.store('vault'); v.readOpenCheckout();"
        "  await new Promise(r => setTimeout(r, 500));"
        "  return await v.create(pw, pw); }",
        arg=PASSWORD,
    )
    check("a vault is created for the checkout", made is True)


def fill_form(page):
    page.click(f"{MODAL} button[title='New secret']")
    page.wait_for_selector(f"{SECTION} .vault-secret-form", state="visible", timeout=15000)
    first = page.locator(f"{SECTION} .vault-form-row").first
    check(
        "the form starts with one hidden field named value",
        page.locator(f"{SECTION} .vault-form-row").count() == 1
        and first.locator("input").first.input_value() == "value"
        and first.locator(".seg-btn.on").inner_text().strip() == "Hidden",
    )
    page.fill(f"{SECTION} .vault-secret-form > input", "api")
    first.locator("input[placeholder='Value']").fill(HIDDEN)
    page.click(f"{SECTION} button:text-is('Add field')")
    second = page.locator(f"{SECTION} .vault-form-row").nth(1)
    second.locator("input[placeholder='Field name']").fill("user")
    second.locator("input[placeholder='Value']").fill("ana")
    page.locator(MODAL).screenshot(path=os.path.join(SHOTS, "wb_vault_secret_form.png"))
    page.click(f"{SECTION} button:text-is('Save')")
    page.wait_for_selector(f"{SECTION} .vault-secret", state="visible", timeout=15000)


def field_value(page, name):
    return page.evaluate(
        "(n) => { const f = [...document.querySelectorAll('.vault-secrets .vault-field:not(.vault-field-head)')]"
        "  .find(x => x.querySelector('.vault-field-name').textContent.trim() === n);"
        "  return f ? f.querySelector('.vault-field-value').textContent.trim() : null; }",
        arg=name,
    )


def field_button(page, name, label):
    return page.locator(f"{SECTION} .vault-field:has(.vault-field-name:text-is('{name}')) button[title='{label}']")


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    daemon_dir = tempfile.mkdtemp(prefix="wbvaultsecrets_store_")
    repo = make_fixture_repo()
    slug = register_fixture(daemon_dir, repo)
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        proc, base = launch(daemon_dir, free_port())
        try:
            context = browser.new_context(viewport={"width": 1440, "height": 900})
            context.grant_permissions(["clipboard-read", "clipboard-write"], origin=base.rstrip("/"))
            page = context.new_page()
            open_project(page, base, slug)
            create_vault(page)
            page.click(VAULT_BUTTON, timeout=15000)
            page.wait_for_selector(f"{MODAL} .vault-tabs", state="visible", timeout=15000)
            os.makedirs(SHOTS, exist_ok=True)
            page.locator(MODAL).screenshot(path=os.path.join(SHOTS, "wb_vault_files_tab.png"))
            page.click(f"{MODAL} .vault-tabs button:text-is('Secrets')", timeout=15000)
            page.wait_for_selector(f"{MODAL} button[title='New secret']", state="visible", timeout=15000)
            fill_form(page)
            name = page.inner_text(f"{SECTION} .vault-secret-name")
            check("the list shows the secret", name == "api", f"{name!r}")
            user, hidden = field_value(page, "user"), field_value(page, "value")
            check("the text field shows its value", user == "ana", f"{user!r}")
            check("the hidden field shows dots, not its value", hidden is not None and HIDDEN not in hidden and "•" in hidden, f"{hidden!r}")
            os.makedirs(SHOTS, exist_ok=True)
            shot = os.path.join(SHOTS, "wb_vault_secrets_1001.png")
            page.locator(MODAL).screenshot(path=shot)
            print(f"  screenshot: {shot}", flush=True)
            field_button(page, "value", "Show").click()
            page.wait_for_function(
                "(v) => document.querySelector('.vault-secrets').textContent.includes(v)", arg=HIDDEN, timeout=15000
            )
            check("Show puts the hidden value on the page", field_value(page, "value") == HIDDEN)
            page.click(f"{MODAL} .modal-x")
            page.wait_for_function(
                "(v) => !document.querySelector('.vault-secrets').textContent.includes(v)", arg=HIDDEN, timeout=15000
            )
            check("closing the modal takes the value off the page", True)
            page.click(VAULT_BUTTON, timeout=15000)
            page.click(f"{MODAL} .vault-tabs button:text-is('Secrets')", timeout=15000)
            page.wait_for_selector(f"{SECTION} .vault-secret", state="visible", timeout=15000)
            field_button(page, "value", "Copy").click()
            page.wait_for_function(
                "async (v) => (await navigator.clipboard.readText()) === v", arg=HIDDEN, timeout=15000
            )
            check("Copy puts the hidden value on the clipboard", True)
        finally:
            stop(proc)
        browser.close()
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    sys.exit(0 if len(results) == EXPECTED and all(results) else 1)


if __name__ == "__main__":
    main()
