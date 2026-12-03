"""Project rekey through the real two-second push/read path, without a reload.

Run with an isolated daemon and session_test_child. No remote is contacted.
The hidden case blocks push delivery, then uses the existing online read trigger.
"""
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time

from playwright.sync_api import sync_playwright

sys.stdout.reconfigure(encoding="utf-8")
ROOT = Path(__file__).resolve().parents[3]
HELPERS = runpy.run_path(str(ROOT / "tests/browser/files/wb_viewer_wait_and_controls.py"))
TARGET = Path(os.environ.get("RALPHY_WB_TARGET", ROOT / "target/debug"))
CHILD = TARGET / ("session_test_child.exe" if os.name == "nt" else "session_test_child")


def run_case(browser, hidden):
    with tempfile.TemporaryDirectory(prefix="project-rekey-") as temporary:
        base = Path(temporary)
        repo = base / "project"
        repo.mkdir()
        subprocess.run(["git", "init", str(repo)], check=True, capture_output=True, encoding="utf-8")
        (repo / "README.md").write_text("fixture\n", encoding="utf-8")
        for args in [["config", "user.email", "fixture@example.com"],
                     ["config", "user.name", "Fixture"], ["add", "README.md"],
                     ["commit", "-m", "fixture"]]:
            subprocess.run(["git", "-C", str(repo), *args], check=True,
                           capture_output=True, encoding="utf-8")
        store = str(base / "daemon")
        slug = HELPERS["register_fixture"](store, str(repo))
        (Path(store) / "daemon.toml").write_text(
            'id = "01KYZ8Q3W4E5R6T7Y8V9J0P1A2"\nname = "fixture"\navatar = "test"\n',
            encoding="utf-8")
        port = HELPERS["free_port"]()
        previous = os.environ.get("RALPHY_DAEMON_AGENT_OVERRIDE")
        os.environ["RALPHY_DAEMON_AGENT_OVERRIDE"] = str(CHILD)
        try:
            process = HELPERS["launch"](store, port)
        finally:
            if previous is None:
                os.environ.pop("RALPHY_DAEMON_AGENT_OVERRIDE")
            else:
                os.environ["RALPHY_DAEMON_AGENT_OVERRIDE"] = previous
        context = browser.new_context(viewport={"width": 1440, "height": 900})
        try:
            url = f"http://127.0.0.1:{port}/"
            assert HELPERS["wait_listening"](url)
            page = context.new_page()
            page.goto(url)
            page.wait_for_load_state("networkidle")
            page.wait_for_function("() => Alpine.store('projects').projects.length === 1")
            page.evaluate("slug => Alpine.$data(document.querySelector('[x-data]')).toggle(slug)", slug)
            page.evaluate("repo => WBConsole.open({repo, plain: true})", slug)
            page.wait_for_function("() => document.querySelector('.session-window')?._deskDaemonId")
            page.wait_for_function("() => Alpine.store('projects').liveSessions.length === 1")
            page.evaluate("""() => {
                const w = document.querySelector('.session-window');
                window.rekeyBefore = {win:w, term:w._term, xterm:w._term.term,
                    id:w._deskId, session:w._term.sessionId, daemon:w._deskDaemonId,
                    name:w._deskConsoleName};
                w._term.term.paste('REKEY-SCROLL-TEXT\\r');
            }""")
            page.wait_for_function("""() => {
                const buffer = document.querySelector('.session-window')._term.term.buffer.active;
                return Array.from({length:buffer.length}, (_, i) =>
                    buffer.getLine(i)?.translateToString(true)).join(' ').includes('GOT:REKEY-SCROLL-TEXT');
            }""")
            requests = []
            page.on("request", lambda r: requests.append(r.url) if "/api/repos" in r.url else None)
            if hidden:
                page.evaluate("""() => {
                    Object.defineProperty(document, 'visibilityState', {configurable:true, value:'hidden'});
                    document.dispatchEvent(new Event('visibilitychange'));
                }""")
                # Pause the page so it cannot receive the invalidation; resume must read.
                cdp = context.new_cdp_session(page)
                cdp.send("Page.setWebLifecycleState", {"state": "frozen"})
            started = time.monotonic()
            subprocess.run(["git", "-C", str(repo), "remote", "add", "origin",
                            "https://github.com/rekey-fixture/canonical.git"],
                           check=True, capture_output=True, encoding="utf-8")
            if hidden:
                time.sleep(3)
                cdp.send("Page.setWebLifecycleState", {"state": "active"})
                page.evaluate("""() => {
                    Object.defineProperty(document, 'visibilityState', {configurable:true, value:'visible'});
                    document.dispatchEvent(new Event('visibilitychange'));
                    window.dispatchEvent(new Event('online'));
                }""")
            canonical = "rekey-fixture/canonical"
            page.wait_for_function("""ref => {
                const p = Alpine.store('projects'), w = document.querySelector('.session-window');
                return p.openSlug === ref && w._deskRepo === ref &&
                    p.liveSessions.length === 1 && p.liveSessions[0].repo === ref &&
                    p.projects.length === 1 && p.projects[0].state === 'live';
            }""", arg=canonical, timeout=20000)
            assert requests, "the existing invalidation/resume path must read repos"
            facts = page.evaluate("""ref => {
                const b = window.rekeyBefore, w = document.querySelector('.session-window');
                const p = Alpine.store('projects'), s = p.liveSessions[0];
                const menu = Alpine.$data(document.querySelector('[x-data="wbConsoleMenus"]'));
                const buffer = w._term.term.buffer.active;
                let text = '';
                for (let i=0; i<buffer.length; i++) text += buffer.getLine(i)?.translateToString(true);
                return {same: w === b.win && w._term === b.term && w._term.term === b.xterm,
                    id:w._deskId === b.id && s.record === b.id,
                    session:s.id === b.session && s.daemon_id === b.daemon,
                    name:w._deskConsoleName === b.name,
                    scroll:text.includes('REKEY-SCROLL-TEXT'), title:w._title.title,
                    list:WBConsole.list().map(row => row.repo),
                    header:menu.consoleMenuHead(), live:menu.consoleItems().find(row => row.plain).live};
            }""", canonical)
            assert all(facts[key] for key in ["same", "id", "session", "name", "scroll"]), facts
            assert facts["list"] == [canonical] and facts["header"] == "canonical", facts
            assert facts["live"] == 1 and canonical in facts["title"], facts
            desk = context.request.get(url + "api/desk").json()
            assert len(desk["windows"]) == 1, desk
            assert desk["windows"][0]["repo"] == canonical, desk
            assert desk["windows"][0]["id"] == page.evaluate("rekeyBefore.id"), desk
            page.wait_for_function("() => window.rekeyBefore.id === document.querySelector('.session-window')._deskId")
            print(json.dumps({"hidden": hidden, "seconds": round(time.monotonic()-started, 2),
                              "repos_reads": len(requests), **facts}), flush=True)
        except Exception:
            print(page.evaluate("() => ({body:document.body.innerText.slice(-2500), windows:WBConsole.list()})"), flush=True)
            raise
        finally:
            for session in context.request.get(url + "api/sessions").json():
                response = context.request.post(url + "api/sessions/close", params={
                    "id": session["id"], "repo": session["repo"]})
                assert response.ok
            context.close()
            HELPERS["stop"](process)
            time.sleep(1)


def main():
    if os.environ.get("RALPHY_TEST_SKIP_BUILD") != "1":
        subprocess.run(["cargo", "build", "--locked", "--workspace"], cwd=ROOT, check=True)
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for hidden in [False, True]:
                run_case(browser, hidden)
        finally:
            browser.close()


if __name__ == "__main__":
    main()
