"""Browser check of a file outside the checkout: the vault modal adds and lists it.

In Chromium, over a REAL daemon:

  1. an empty vault shows the two ways to add a file; "Add a file" lists the
     folders and the files of a folder outside the checkout, with the path as
     folder buttons, and Add keeps the picked file under its absolute path;
  2. a change to that file gives a new version, so the vault follows it;
  3. the vault entry list shows the absolute path.

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` on a free port, so the
operator's own daemon is untouched. It is stopped by its own subprocess handle,
never by name. The outside file lives in a temp folder; no real file is read. A
screenshot of the empty tab, of the picker and of the list go to `.ralphy/screenshots/`.

Requires `playwright` (`pip install playwright`, then `playwright install chromium`).
Run: python tests/browser/files/wb_vault_outside_1003.py   (exit 0 = all pass)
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
PASSWORD = "correct-horse-vault-browser-1003"
VAULT_BUTTON = ".files-pane .head-act:has(svg[data-lucide='vault'])"
MODAL = ".vault-modal"
OUTSIDE = ".vault-outside"
OUTSIDE_NAME = "outside-1003.env"
FIRST = b"OUTSIDE_TOKEN=1\n"
SECOND = b"OUTSIDE_TOKEN=2\n"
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
    d = tempfile.mkdtemp(prefix="wbvaultoutside_repo_")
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
    empty = tempfile.mkdtemp(prefix="wbvaultoutside_empty_")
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


def same_path(a, b):
    return os.path.normcase(os.path.realpath(a)) == os.path.normcase(os.path.realpath(b))


def entry_paths(page):
    return page.evaluate("() => Alpine.store('vault').list.map(e => e.path)")


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    daemon_dir = tempfile.mkdtemp(prefix="wbvaultoutside_store_")
    repo = make_fixture_repo()
    slug = register_fixture(daemon_dir, repo)
    outside_dir = tempfile.mkdtemp(prefix="wbvaultoutside_files_")
    (Path(outside_dir) / "sub").mkdir()
    outside = Path(outside_dir) / OUTSIDE_NAME
    outside.write_bytes(FIRST)
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        proc, base = launch(daemon_dir, free_port())
        try:
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            open_project(page, base, slug)
            create_vault(page)
            page.click(VAULT_BUTTON, timeout=15000)
            ways = page.locator(OUTSIDE + " .vault-ways")
            ways.wait_for(state="visible", timeout=15000)
            check("an empty vault says how to add a file", "right-click a file" in ways.inner_text(), ways.inner_text())
            os.makedirs(SHOTS, exist_ok=True)
            page.locator(MODAL).screenshot(path=os.path.join(SHOTS, "wb_vault_outside_1003_empty.png"))
            ways.locator("button[title='Add a file']").click()
            field = page.locator(OUTSIDE + " input")
            field.wait_for(state="visible", timeout=15000)
            field.fill(outside_dir + os.sep)
            rows = OUTSIDE + " .add-project-item .add-project-name"
            page.locator(rows, has_text=OUTSIDE_NAME).wait_for(timeout=15000)
            labels = page.locator(rows).all_inner_texts()
            check("the picker lists the folders and the files", "sub" in labels and OUTSIDE_NAME in labels, f"{labels!r}")
            crumbs = page.locator(OUTSIDE + " .vault-pick-crumbs button").all_inner_texts()
            check("the path shows as folder buttons", crumbs[-1] == Path(outside_dir).name, f"{crumbs!r}")
            blocked = page.locator(OUTSIDE + " .btn", has_text="Add").last.is_disabled()
            check("Add waits for a file", blocked)
            page.locator(rows, has_text=OUTSIDE_NAME).click()
            page.locator(OUTSIDE + " .vault-pick").screenshot(path=os.path.join(SHOTS, "wb_vault_outside_1003_picker.png"))
            page.locator(OUTSIDE + " .btn.accent", has_text="Add").click()
            page.wait_for_function("() => Alpine.store('vault').list.length === 1", timeout=15000)
            paths = entry_paths(page)
            check("the vault lists the file under its absolute path", len(paths) == 1 and same_path(paths[0], str(outside)), f"{paths!r}")
            shown = page.locator(".vault-entry .vault-entry-path").all_inner_texts()
            check("the modal shows that path", len(shown) == 1 and same_path(shown[0], str(outside)), f"{shown!r}")
            check("the picker closes after Add", page.locator(OUTSIDE + " input").is_hidden())
            page.locator(MODAL).screenshot(path=os.path.join(SHOTS, "wb_vault_outside_1003.png"))
            outside.write_bytes(SECOND)
            page.locator(".vault-entry button[title='View']").click()
            page.wait_for_function("() => Alpine.store('vault').viewed !== null", timeout=15000)
            deadline = time.time() + 20
            versions = 1
            while time.time() < deadline and versions < 2:
                # The view hides the list: read the shown entry again through the store.
                page.evaluate("async () => { const v = Alpine.store('vault'); await v.view(v.viewed.path); }")
                time.sleep(0.5)
                versions = page.locator(".vault-version").count()
            check("a change to the file gives a new version", versions >= 2, f"{versions} versions")
        finally:
            stop(proc)
        browser.close()
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    sys.exit(0 if len(results) == EXPECTED and all(results) else 1)


if __name__ == "__main__":
    main()
