"""Browser check: the Cloud storage row in the foot of the vault modal.

In Chromium, over a REAL daemon with a new vault. The script does not connect a
storage provider, so it sets the `cloud` state of the vault store in the
page, in the shapes `cloudOfReply` reads, and checks what the row shows:

  1. with `available` false (no provider), the foot has no Cloud storage row;
  2. a sent copy: the row is in the foot, left of Close, with the switch on,
     "Cloud storage · Sent 3 minutes ago", and no Try again; screenshot;
  3. a failed send: the state is in the warn color, with Try again; screenshot;
  4. the vault copies off in Settings: "Off in Settings", the switch off and
     disabled;
  5. the old card (Do not send, Send now) is gone, and the conflict block
     stays hidden with no conflict;
  6. no page errors.

The daemon runs over a SCRATCH `RALPHY_DAEMON_DIR`; it is stopped by its own
subprocess handle, never by name.

Run: python tests/browser/files/wb_vault_cloud_row.py   (exit 0 = all pass)
"""

import os
import subprocess
import sys
import tempfile
from pathlib import Path

from playwright.sync_api import sync_playwright

sys.path.insert(0, str(Path(__file__).resolve().parent))
from wb_vault_create_998 import (  # noqa: E402
    MODAL, PASSWORD, REPO_ROOT, SHOTS, free_port, launch, make_fixture_repo,
    open_vault_modal, register_fixture, stop,
)

ROW = f"{MODAL} .modal-foot .vault-cloud"
EXPECTED = 13
results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def set_cloud(page, **extra):
    cloud = {
        "available": True, "state": "sent", "sentAt": None, "error": None,
        "pendingSince": None, "excluded": False, "vaultSpace": True, "conflict": [],
    }
    cloud.update(extra)
    page.evaluate("(c) => { Alpine.store('vault').cloud = c; }", cloud)
    page.wait_for_timeout(100)


def row_facts(page):
    return page.evaluate(
        "(sel) => { const r = document.querySelector(sel);"
        "  const box = r.querySelector('input');"
        "  const retry = r.querySelector('.vault-cloud-retry');"
        "  const state = r.querySelector('.vault-cloud-state');"
        "  const close = [...document.querySelectorAll('.vault-modal .modal-foot .btn')]"
        "    .find(b => b.textContent.trim() === 'Close');"
        "  const dot = getComputedStyle(state, '::before').content.replace(/\"/g, '');"
        "  const text = [...r.children].filter(e => e.offsetParent !== null || e.tagName === 'LABEL')"
        "    .map(e => (e === state ? dot : '') + e.innerText.trim()).filter(t => t).join(' ');"
        "  return { shown: r.offsetParent !== null, text: text.replace(/\\s+/g, ' ').trim(),"
        "    on: box.checked, off: box.disabled, retry: retry.offsetParent !== null,"
        "    stateColor: getComputedStyle(state).color,"
        "    mutedColor: getComputedStyle(r).color,"
        "    leftOfClose: r.getBoundingClientRect().right <= close.getBoundingClientRect().left }; }",
        ROW,
    )


def create_vault(page):
    page.wait_for_selector(".vault-create", state="visible", timeout=15000)
    fields = page.locator(".vault-create input[type=password]")
    fields.nth(0).fill(PASSWORD)
    fields.nth(1).fill(PASSWORD)
    page.locator(f"{MODAL} .modal-foot .btn.accent", has_text="Create").click()
    page.wait_for_selector(".vault-list", state="visible", timeout=15000)


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "-p", "ralphy-cli", "--bin", "ralphy"], cwd=REPO_ROOT, check=True)
    daemon_dir = tempfile.mkdtemp(prefix="wbvcloud_reg_")
    repo = make_fixture_repo()
    slug = register_fixture(daemon_dir, repo)
    proc, base = launch(daemon_dir, free_port())
    os.makedirs(SHOTS, exist_ok=True)
    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True, args=["--disable-webgl", "--disable-gpu"])
            page = browser.new_context(viewport={"width": 1280, "height": 800}).new_page()
            thrown = []
            page.on("pageerror", lambda e: thrown.append(str(e)))
            open_vault_modal(page, base, slug)
            create_vault(page)

            set_cloud(page, available=False)
            check("with no provider the foot has no Cloud storage row", not page.is_visible(ROW))

            set_cloud(page, sentAt=page.evaluate("() => new Date(Date.now() - 180000).toISOString()"))
            f = row_facts(page)
            check("a sent copy shows the row in the foot, left of Close",
                  f["shown"] and f["leftOfClose"], f"facts={f!r}")
            check("the row reads Cloud storage · Sent 3 minutes ago",
                  f["text"] == "Cloud storage · Sent 3 minutes ago", f"got={f['text']!r}")
            check("the switch is on and can be turned", f["on"] and not f["off"])
            check("there is no Try again while the copy is fine", not f["retry"])
            shot = os.path.join(SHOTS, "wb_vault_cloud_row_sent.png")
            page.locator(MODAL).screenshot(path=shot)
            check("screenshot of the sent row", os.path.isfile(shot), shot)

            set_cloud(page, state="failed", error="The storage is full.")
            f = row_facts(page)
            check("a failed send shows its reason and Try again",
                  f["text"] == "Cloud storage · Failed: The storage is full. Try again" and f["retry"],
                  f"got={f['text']!r}")
            check("the failed state is in a color of its own",
                  f["stateColor"] != f["mutedColor"], f"{f['stateColor']} vs {f['mutedColor']}")
            shot = os.path.join(SHOTS, "wb_vault_cloud_row_failed.png")
            page.locator(f"{MODAL} .modal-foot").screenshot(path=shot)

            set_cloud(page, vaultSpace=False)
            f = row_facts(page)
            check("off in Settings: the row says so, the switch is off and disabled",
                  f["text"] == "Cloud storage · Off in Settings" and not f["on"] and f["off"],
                  f"facts={f!r}")

            body = page.inner_text(MODAL)
            check("the old card is gone", "Send now" not in body and "Do not send" not in body)
            check("the conflict block is hidden with no conflict",
                  not page.is_visible(f"{MODAL} .vault-cloud-conflict"))
            check("no page errors were thrown", not thrown, f"got={thrown}")
            check("the vault file exists", (Path(repo) / ".ralphy.vault").is_file())
            browser.close()
    finally:
        stop(proc)

    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    if len(results) != EXPECTED:
        print(f"[FAIL] the script ran {len(results)} checks, expected {EXPECTED}", flush=True)
        sys.exit(1)
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
