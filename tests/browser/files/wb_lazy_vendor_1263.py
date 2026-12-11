"""Browser acceptance: the diagram library and the note editor load on first use.

One Playwright pass over a REAL daemon on a scratch `RALPHY_DAEMON_DIR` and a
port free at run time. The daemon and fixture helpers are
`wb_rendered_files.py`'s.

L1  a page with no diagram and no note fetches neither `vendor/mermaid.min.js`
    nor `vendor/crepe/crepe.js`
L2  a `.mmd` file draws an SVG, and the page loaded the diagram library once:
    one warm-up `fetch` and one `<script>` request (it runs with no AMD `define`)
M   after that load `window.define` is Monaco's function again, and Edit on the
    `.mmd` file mounts a Monaco editor
L3  a new note card mounts its editor, and the page fetched the editor once
E   no page errors were thrown

The daemon is stopped by its own subprocess handle, NEVER by name.

Run: python tests/browser/files/wb_lazy_vendor_1263.py   (exit 0 = all pass)
     RALPHY_TEST_SKIP_BUILD=1 skips the build of the binary.
"""

import os
import socket
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wb_rendered_files as R  # noqa: E402  the daemon and fixture helpers
from playwright.sync_api import sync_playwright  # noqa: E402

sys.stdout.reconfigure(encoding="utf-8")

MERMAID = "/vendor/mermaid.min.js"
CREPE = "/vendor/crepe/crepe.js"
SHOT_DIR = os.path.join(R.REPO_ROOT, ".ralphy", "screenshots")

results = []


def check(name, ok, detail=""):
    results.append(bool(ok))
    print(f"[{'PASS' if ok else 'FAIL'}] {name} {detail}", flush=True)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def fetched(requests, path):
    return len(kinds(requests, path))


def kinds(requests, path):
    return sorted(kind for url, kind in requests if url.split("?", 1)[0].endswith(path))


def create_note(page, slug):
    return page.evaluate(
        """([repo]) => { const ws = document.getElementById('workspace');
          return WBNotes.create({ repo, viewport: { width: ws.clientWidth, height: ws.clientHeight },
                                  offset: { left: ws.scrollLeft, top: ws.scrollTop } }); }""",
        [slug],
    )


def run(page, slug, requests, errors):
    page.goto(R.BASE)
    page.wait_for_selector("[x-data]", timeout=8000)
    page.wait_for_function("() => Alpine.store('projects').projects.length === 1", timeout=15000)
    page.wait_for_load_state("networkidle")
    page.wait_for_timeout(1500)
    check(
        "L1 a page with no diagram and no note fetches neither file",
        fetched(requests, MERMAID) == 0 and fetched(requests, CREPE) == 0,
        f"mermaid={fetched(requests, MERMAID)} crepe={fetched(requests, CREPE)}",
    )

    R.open_path(page, slug, "docs/flow.mmd")
    sel = R.pane("docs/flow.mmd")
    try:
        R.wait_svg(page, sel)
    except Exception as e:
        print(f"[INFO] no diagram drawn: {e}", flush=True)
    check(
        "L2 a .mmd file draws an SVG, and the diagram library was loaded once",
        R.svg_count(page, sel) == 1 and kinds(requests, MERMAID) == ["fetch", "script"],
        f"svgs={R.svg_count(page, sel)} mermaid={kinds(requests, MERMAID)}",
    )
    page.screenshot(path=os.path.join(SHOT_DIR, "1263-lazy-mermaid.png"))

    define = page.evaluate("() => typeof window.define")
    page.locator(f'{sel} [data-act="toggle"]').click()
    try:
        page.wait_for_function(
            "(s) => !!document.querySelector(s + ' .md-editor .monaco-editor')", arg=sel, timeout=30000
        )
    except Exception as e:
        print(f"[INFO] no Monaco editor mounted: {e}", flush=True)
    monaco = page.evaluate("(s) => !!document.querySelector(s + ' .md-editor .monaco-editor')", sel)
    check(
        "M after the diagram load, define is a function and Monaco mounts",
        define == "function" and monaco,
        f"define={define} monaco={monaco}",
    )

    page.evaluate("() => { Alpine.store('tabs').activate('consoles'); }")
    nid = create_note(page, slug)
    try:
        page.wait_for_function("(id) => !!WBNotes.cardEl(id)?._noteEditor", arg=nid, timeout=20000)
    except Exception as e:
        print(f"[INFO] no editor mounted: {e}", flush=True)
    mounted = page.evaluate(
        "(id) => { const el = WBNotes.cardEl(id);"
        " return !!el?._noteEditor && !!el.querySelector('.note-body .milkdown'); }",
        nid,
    )
    check(
        "L3 a note card's editor mounts, and the editor was fetched once",
        mounted
        and kinds(requests, CREPE) == ["script"]
        and kinds(requests, MERMAID) == ["fetch", "script"],
        f"mounted={mounted} crepe={kinds(requests, CREPE)} mermaid={kinds(requests, MERMAID)}",
    )
    page.screenshot(path=os.path.join(SHOT_DIR, "1263-lazy-note.png"))
    check("E no page errors were thrown", not errors, str(errors))


def main():
    os.makedirs(SHOT_DIR, exist_ok=True)
    R.PORT = free_port()
    R.BASE = f"http://127.0.0.1:{R.PORT}/"
    R.build()
    daemon_dir = tempfile.mkdtemp(prefix="wb1263_")
    slug = R.register_fixture(daemon_dir, R.make_fixture_repo())
    proc = R.launch(daemon_dir)
    try:
        if not R.wait_listening(R.BASE):
            check("daemon listening", False)
        else:
            with sync_playwright() as p:
                browser = p.chromium.launch()
                page = browser.new_context(viewport={"width": 1600, "height": 1000}).new_page()
                requests, errors = [], []
                page.on("request", lambda r: requests.append((r.url, r.resource_type)))
                page.on("pageerror", lambda e: errors.append(str(e)))
                run(page, slug, requests, errors)
                browser.close()
    finally:
        R.stop(proc)

    print(f"\n{sum(results)}/{len(results)} checks passed", flush=True)
    # Pinned exactly: a scenario that silently stops running must not pass.
    if len(results) != 5:
        print(f"[FAIL] expected 5 checks, ran {len(results)}", flush=True)
        sys.exit(1)
    sys.exit(0 if all(results) else 1)


if __name__ == "__main__":
    main()
