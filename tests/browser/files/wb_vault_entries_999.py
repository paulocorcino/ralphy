"""Browser check of the vault entries: add a file from the tree, see its mark, get a second version.

In Chromium, over a REAL daemon:

  1. a file row of the tree has "Add to vault" in its menu, and a folder row has not;
  2. "Add to vault" puts the mark (`wb-vault`) on the row, painted as a dot;
  3. the vault modal lists the file with its state and the time of its last version;
  4. a change of the file on disk gives a second version, which the list shows as
     a new size (the capture waits for a quiet second, so the check polls).

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR` on a free port, so the
operator's own daemon is untouched. It is stopped by its own subprocess handle,
never by name. A screenshot of the list goes to `.ralphy/screenshots/`.

Requires `playwright` (`pip install playwright`, then `playwright install chromium`).
Run: python tests/browser/files/wb_vault_entries_999.py   (exit 0 = all pass)
"""

import os
import re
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
PASSWORD = "correct-horse-vault-browser-999"
VAULT_BUTTON = ".files-pane .head-act:has(svg[data-lucide='vault'])"
MODAL = ".vault-modal"
FIRST = b"TOKEN=1\n"
SECOND = b"TOKEN=22\n"
EXPECTED = 7

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def make_fixture_repo():
    d = tempfile.mkdtemp(prefix="wbvaultentries_repo_")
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
    empty = tempfile.mkdtemp(prefix="wbvaultentries_empty_")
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


def list_size(page):
    return page.evaluate(
        "async () => { const v = Alpine.store('vault'); await v.request('vault.list');"
        "  const e = v.list.find(x => x.path === 'app.env'); return e ? e.size : null; }"
    )


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    daemon_dir = tempfile.mkdtemp(prefix="wbvaultentries_store_")
    repo = make_fixture_repo()
    slug = register_fixture(daemon_dir, repo)
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        proc, base = launch(daemon_dir, free_port())
        try:
            page = browser.new_context(viewport={"width": 1440, "height": 900}).new_page()
            open_project(page, base, slug)
            create_vault(page)
            file_menu = menu_labels(page, "app.env")
            check("a file row has Add to vault", file_menu is not None and "Add to vault" in file_menu, f"{file_menu}")
            page.evaluate(
                "() => [...document.querySelectorAll('#ctxmenu > button.ctx-item')]"
                "  .find(b => b.querySelector('span')?.textContent.trim() === 'Add to vault').click()"
            )
            page.wait_for_function(
                "() => [...document.querySelectorAll('.wb-host .wb-row.wb-vault')]"
                "  .some(r => r.querySelector('.wb-title')?.textContent.trim() === 'app.env')",
                timeout=15000,
            )
            mark = row_mark(page, "app.env")
            check("the row of the file has the mark, painted as a dot", mark["marked"] and mark["dot"] == "6px", f"{mark}")
            folder_menu = menu_labels(page, "docs")
            check("a folder row has no Add to vault", folder_menu is not None and "Add to vault" not in folder_menu)
            close_menu(page)
            page.click(VAULT_BUTTON, timeout=15000)
            page.wait_for_selector(".vault-entry-list .vault-entry", state="visible", timeout=15000)
            row = page.inner_text(".vault-entry-list .vault-entry")
            check("the list shows the path, the time and the size", "app.env" in row and re.search(r"\b20\d\d\b", row) and "bytes" in row, f"{row!r}")
            os.makedirs(SHOTS, exist_ok=True)
            shot = os.path.join(SHOTS, "wb_vault_entries_999.png")
            page.locator(MODAL).screenshot(path=shot)
            print(f"  screenshot: {shot}", flush=True)
            first = list_size(page)
            (Path(repo) / "app.env").write_bytes(SECOND)
            deadline = time.time() + 30
            size = first
            while time.time() < deadline and size != len(SECOND):
                time.sleep(0.5)
                size = list_size(page)
            check("the first version is the file as it was added", first == len(FIRST), f"size={first}")
            check("a change of the file gives a second version", size == len(SECOND), f"size={size}")
        finally:
            stop(proc)
        browser.close()
    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    sys.exit(0 if len(results) == EXPECTED and all(results) else 1)


if __name__ == "__main__":
    main()
