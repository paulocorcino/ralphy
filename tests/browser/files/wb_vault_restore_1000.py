"""Browser check of view and restore: a deleted file is restored from the vault modal.

In Chromium, over a REAL daemon:

  1. an entry of the vault modal opens in a read-only editor with its text;
  2. Restore asks first, naming the target, and writes the deleted file back;
  3. Restore over an existing file asks again, with the difference; Cancel keeps
     the file, and Replace writes the version.

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` on a free port, so the
operator's own daemon is untouched. It is stopped by its own subprocess handle,
never by name. A screenshot of the list goes to `.ralphy/screenshots/`.

Requires `playwright` (`pip install playwright`, then `playwright install chromium`).
Run: python tests/browser/files/wb_vault_restore_1000.py   (exit 0 = all pass)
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
FILES = "Alpine.$data(document.querySelector('[x-data=\"wbFiles\"]'))"
PASSWORD = "correct-horse-vault-browser-1000"
VAULT_BUTTON = ".files-pane .head-act:has(svg[data-lucide='vault'])"
MODAL = ".vault-modal"
FIRST = b"TOKEN=1\n"
EDITED = b"TOKEN=edited\n"
EXPECTED = 9

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def make_fixture_repo():
    d = tempfile.mkdtemp(prefix="wbvaultrestore_repo_")
    (Path(d) / ".gitignore").write_text(".ralphy/\n", encoding="utf-8")
    (Path(d) / "app.env").write_bytes(FIRST)
    (Path(d) / "docs").mkdir()
    (Path(d) / "docs" / "note.txt").write_text("note\n", encoding="utf-8")
    for args in (
        ["git", "init"],
        ["git", "config", "user.email", "wbvault@example.com"],
        ["git", "config", "user.name", "wbvault"],
        ["git", "add", ".gitignore", "docs"],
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
    empty = tempfile.mkdtemp(prefix="wbvaultrestore_empty_")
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
    wait_row(page, "app.env")


def wait_row(page, title):
    page.wait_for_function(
        "(t) => [...document.querySelectorAll('.wb-host .wb-row')]"
        "  .some(r => r.offsetParent !== null && r.querySelector('.wb-title')?.textContent.trim() === t)",
        arg=title,
        timeout=15000,
    )


def create_vault(page):
    """The vault of the checkout, made through the store as the modal does."""
    made = page.evaluate(
        "async (pw) => { const v = Alpine.store('vault'); v.readOpenCheckout();"
        "  await new Promise(r => setTimeout(r, 500));"
        "  return await v.create(pw, pw); }",
        arg=PASSWORD,
    )
    check("a vault is created for the checkout", made is True)


def menu_labels(page, rel):
    """The labels of the tree menu over the node at `rel`."""
    return page.evaluate(
        "(rel) => { const c = " + FILES + ";"
        "  const n = c.tree().findFirst(x => c.relPath(x) === rel);"
        "  if (!n) return null; n.setActive(); c.showMenu(120, 120, n);"
        "  return [...document.querySelectorAll('#ctxmenu > button.ctx-item')]"
        "    .map(b => b.querySelector('span')?.textContent.trim()); }",
        arg=rel,
    )


def close_menu(page):
    page.keyboard.press("Escape")


def row_mark(page, title):
    return page.evaluate(
        "(t) => { const r = [...document.querySelectorAll('.wb-host .wb-row')]"
        "  .find(r => r.querySelector('.wb-title')?.textContent.trim() === t);"
        "  if (!r) return null;"
        "  return { marked: r.classList.contains('wb-vault'),"
        "    dot: getComputedStyle(r.querySelector('.wb-title'), '::after').width }; }",
        arg=title,
    )


def add_to_vault(page):
    """Adds the file through the store, as the tree menu does, and waits for its entry."""
    page.evaluate("async () => { await Alpine.store('vault').add('app.env'); }")
    page.wait_for_function("() => Alpine.store('vault').list.some(e => e.path === 'app.env')", timeout=15000)


def confirm_dialog(page):
    """The text of the confirm dialog once it is open."""
    page.wait_for_selector(".confirm-modal", state="visible", timeout=15000)
    return page.inner_text(".confirm-modal .confirm-body")


def answer(page, label):
    page.locator(".confirm-modal .modal-foot .btn", has_text=label).click()
    page.wait_for_selector(".confirm-modal", state="hidden", timeout=15000)


def answer_then_replace(page):
    """Restore over a file that exists: the second confirm, with the difference, opens at once."""
    page.locator(".confirm-modal .modal-foot .btn", has_text="Restore").click()
    page.wait_for_selector(".confirm-modal .modal-foot .btn:text-is('Replace')", state="visible", timeout=15000)
    return page.inner_text(".confirm-modal .confirm-body")


def wait_content(path, expected, timeout=20):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if path.exists() and path.read_bytes() == expected:
            return True
        time.sleep(0.3)
    return False


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    daemon_dir = tempfile.mkdtemp(prefix="wbvaultrestore_store_")
    repo = make_fixture_repo()
    slug = register_fixture(daemon_dir, repo)
    target = Path(repo) / "app.env"
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        proc, base = launch(daemon_dir, free_port())
        try:
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            open_project(page, base, slug)
            create_vault(page)
            add_to_vault(page)
            target.unlink()
            page.click(VAULT_BUTTON, timeout=15000)
            page.wait_for_selector(".vault-entry-list .vault-entry", state="visible", timeout=15000)
            page.locator(".vault-entry button[title='View']").click()
            page.wait_for_selector(".vault-pane .monaco-editor", state="visible", timeout=20000)
            text = page.inner_text(".vault-pane .view-lines")
            check("the entry opens in the editor with its text", "TOKEN=1" in text, f"{text!r}")
            raw = page.evaluate("() => monaco.editor.getEditors().map(e => e.getRawOptions().readOnly)")
            check("the editor is read-only", raw == [True], f"readOnly={raw}")
            os.makedirs(SHOTS, exist_ok=True)
            page.locator(MODAL).screenshot(path=os.path.join(SHOTS, "wb_vault_restore_1000.png"))
            page.locator(".vault-restore .btn", has_text="Restore").first.click()
            ask = confirm_dialog(page)
            check("Restore asks first and names the target", "app.env" in ask and not target.exists(), f"{ask!r}")
            answer(page, "Restore")
            check("the deleted file is restored", wait_content(target, FIRST))
            target.write_bytes(EDITED)
            page.locator(".vault-restore .btn", has_text="Restore").first.click()
            confirm_dialog(page)
            diff = answer_then_replace(page)
            check("a file that exists asks again with the difference", "TOKEN=edited" in diff and "TOKEN=1" in diff, f"{diff!r}")
            answer(page, "Cancel")
            check("Cancel keeps the file as it is", wait_content(target, EDITED))
            page.locator(".vault-restore .btn", has_text="Restore").first.click()
            confirm_dialog(page)
            answer_then_replace(page)
            answer(page, "Replace")
            check("Replace writes the version", wait_content(target, FIRST))
            done = page.inner_text(".vault-restore .sec-note")
            check("the modal says where the file was restored", "Restored to app.env" in done, f"{done!r}")
        finally:
            stop(proc)
        browser.close()
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    sys.exit(0 if len(results) == EXPECTED and all(results) else 1)


if __name__ == "__main__":
    main()
