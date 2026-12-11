"""Steps 2, 3 and 4 of the setup page end in the workbench.

A scratch daemon runs over its own `RALPHY_DAEMON_DIR` (see
`wb_setup_step1.py`). The script opens the setup link, keeps the suggested name
in step 1, skips both login factors in step 2, adds a project from a temporary
git repository in step 3, and skips the first agent in step 4, so it works on
a machine with or without an agent. It checks that the page ends in the
workbench with the new project listed, and that `GET /api/setup` answers 409
with the setup cookie the page held before the end (the cookie value is not printed).

The setup code is a secret: the script never prints it, nor the link, nor an
error text that could hold the link. The daemon is stopped through its own
handle, never by name.

Run: python tests/browser/setup/wb_setup_steps.py   (exit 0 = all pass)
"""

import os
import shutil
import sys
import urllib.error
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wb_setup_step1 as base_check  # noqa: E402
from wb_csp_connect import make_fixture_repo  # noqa: E402

check = base_check.check
PAGE = ".setup-page"
DIALOG = ".modal[aria-label='Add a project']"


def status_of(url, cookie=""):
    """The status of GET `url`, with the cookie header `cookie` when given."""
    request = urllib.request.Request(url, headers={"Cookie": cookie} if cookie else {})
    try:
        with urllib.request.urlopen(request, timeout=10) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code


def step_text(page):
    return page.locator(f"{PAGE} .setup-steps-text").inner_text()


def press(page, label):
    page.locator(f"{PAGE} .setup-actions button", has_text=label).click()


def add_project(page, repo):
    page.locator(f"{PAGE} .setup-body button", has_text="Add project").click()
    page.wait_for_selector(DIALOG, state="visible", timeout=15000)
    # The daemon's start folder (the home folder) fills the field when it
    # arrives; fill the repo only after it, so a late reply cannot replace it.
    page.wait_for_function(
        "() => document.querySelector('#add-project-folder')?.value !== ''",
        timeout=15000,
    )
    page.fill("#add-project-folder", repo)
    primary = page.locator(f"{DIALOG} .modal-foot .btn.accent")
    page.wait_for_function(
        "([s, r]) => { const b = document.querySelector(s);"
        " const f = document.querySelector('#add-project-folder');"
        " return !!b && !b.disabled && !!f && f.value === r; }",
        arg=[f"{DIALOG} .modal-foot .btn.accent", repo],
        timeout=15000,
    )
    primary.click()
    page.wait_for_selector(DIALOG, state="hidden", timeout=15000)


def steps(pw, base, store, daemon):
    repo = make_fixture_repo()
    browser = pw.chromium.launch()
    try:
        page = browser.new_page(viewport={"width": 1200, "height": 800})
        if not base_check.open_setup(page, base_check.setup_link(base, store)):
            check("the setup link shows step 1", False)
            return
        press(page, "Continue")
        page.wait_for_function(
            "() => document.querySelector('.setup-steps-text')?.textContent.includes('Step 2')",
            timeout=15000,
        )
        page.locator(f"{PAGE} button", has_text="Skip the password").click()
        page.locator(f"{PAGE} button", has_text="Skip the authenticator app").click()
        press(page, "Continue")
        page.wait_for_function(
            "() => document.querySelector('.setup-steps-text')?.textContent.includes('Step 3')",
            timeout=15000,
        )
        add_project(page, repo)
        press(page, "Continue")
        page.wait_for_function(
            "() => document.querySelector('.setup-steps-text')?.textContent.includes('Step 4')",
            timeout=15000,
        )
        check("step 4 follows the project step", "First agent" in step_text(page), step_text(page))
        os.makedirs(base_check.SHOTS, exist_ok=True)
        page.screenshot(path=os.path.join(base_check.SHOTS, "wb_setup_step4.png"))
        held = "; ".join(f"{c['name']}={c['value']}" for c in page.context.cookies())
        press(page, "Skip")
        page.wait_for_selector(PAGE, state="hidden", timeout=15000)
        name = os.path.basename(repo)
        listed = page.wait_for_function(
            "(n) => [...document.querySelectorAll('aside, nav, .sidebar, [class*=side]')]"
            ".some((e) => e.innerText.includes(n))",
            arg=name,
            timeout=15000,
        )
        os.makedirs(base_check.SHOTS, exist_ok=True)
        page.screenshot(path=os.path.join(base_check.SHOTS, "wb_setup_end.png"))
        check("the new project is listed", bool(listed))
        done = status_of(base + "/api/setup", held)
        check("the three steps end in the workbench", done == 409, f"GET /api/setup answered {done}")
    finally:
        browser.close()
        shutil.rmtree(repo, ignore_errors=True)


if __name__ == "__main__":
    base_check.scratch_run(steps)
