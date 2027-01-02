"""The scenarios of the detail pane, for `wb_containers_1426.py`.

Scenario h  the pane shows a container of the check, masks its values, and
            follows its log; "Errors" and "Time" change the log; the search finds a
            line, and the earlier lines come above it
Scenario i  Stop and Start in the pane change the container, and say so
Scenario j  Shell opens a tab with a shell in the container; a reload keeps the
            shell and the desk has no record of it; closing the tab leaves no
            process of it in the container, also when it closes at once, and
            leaves the other shell of the same container alive
Scenario k  on a phone the pane covers the list, and Shell opens there too
Scenario l  a start on a port in use says so, and "More detail" has the text of
            the engine; a container that ends with code 1 after Start offers its
            log; an image with no `sh` says that it has no shell, with the text of
            the engine.
            The first two on a phone too
"""

import re
import json
import subprocess
import time

WEB = "ralphy-check-web"
PORT = "ralphy-check-port"
FAILS = "ralphy-check-fails"
NO_SHELL = "ralphy-check-no-shell"
LOGS = """
seq 1 900 | sed 's,.*,GET /start/& 200,'
echo "[web] listening on :80"
i=0
while :; do
  i=$((i+1))
  echo "GET /health 200 ${i}ms"
  [ $((i % 5)) -eq 0 ] && echo "ERROR duplicate key value violates unique constraint" >&2
  sleep 1
done
"""
WIN = "[...document.querySelectorAll('.session-window')].find((w) => w.classList.contains('tab-shown'))"
SHELL_TAB = ".tab:has(.bi-terminal)"


def make_web(docker, labels, image, project, made):
    """A container with a value of each part of Overview, and a log that grows."""
    made.append(
        docker(
            "run", "-d", "--name", WEB, *labels(
                f"com.docker.compose.project={project}", "com.docker.compose.service=web",
            ),
            "-e", "DATABASE_URL=postgres://user:secret-1426@db/web", "-e", "NODE_ENV=production",
            "--tmpfs", "/cache", "--restart", "on-failure:3", "--memory", "128m", "--cpus", "0.5",
            "--health-cmd", "true", "--health-interval", "2s", image, "sh", "-c", LOGS,
        )
    )


def make_failing(docker, labels, image, port, made):
    """One container whose port is in use, one that ends with code 1, one with no `sh`."""
    # Docker Desktop shares a port that it chose itself, so this one is chosen here.
    address = f"127.0.0.1:{port}"
    made.append(docker("run", "-d", "--name", f"{PORT}-owner", *labels(), "-p", f"{address}:80", image, "sleep", "600"))
    made.append(docker("create", "--name", PORT, *labels(), "-p", f"{address}:80", image, "sleep", "600"))
    ends = "echo 'cannot read /etc/app.conf' >&2; sleep 1; exit 1"
    made.append(docker("run", "-d", "--name", FAILS, *labels(), image, "sh", "-c", ends))
    docker("wait", made[-1])
    made.append(docker("run", "-d", "--name", NO_SHELL, *labels(), image, "sleep", "600"))
    docker("exec", made[-1], "rm", "/bin/sh")


def processes(program, container):
    """The command lines that run in the container, without the program that reads them.

    A `Z` is dead: the first process of the container (`sleep`) never collects it.
    """
    done = subprocess.run(
        [program, "exec", container, "ps", "-o", "stat,args"],
        capture_output=True, encoding="utf-8", check=True, stdin=subprocess.DEVNULL,
    )
    rows = [line.split(None, 1) for line in done.stdout.splitlines()[1:]]
    return [args.strip() for stat, args in rows if stat[0] != "Z" and "ps -o" not in args]


def of_shells(program, container):
    """The processes that a shell of this check has in the container."""
    return [args for args in processes(program, container) if args in ("sh", "sleep 4242")]


def select(page, name):
    page.locator(f".container-row:has(.container-name:text-is('{name}'))").first.click()
    page.locator(".containers-detail-state").first.wait_for(state="visible", timeout=10000)


def screen(page):
    """The text of the console that the active tab shows."""
    return page.evaluate(
        f"""() => {{
          const buffer = {WIN}?._term?.term.buffer.active;
          if (!buffer) return "";
          const lines = [];
          for (let i = 0; i < buffer.length; i += 1) lines.push(buffer.getLine(i).translateToString(true));
          return lines.join("\\n").trimEnd();
        }}"""
    )


def until(page, ready, seconds=15):
    """The last value of `ready()`, as soon as it is true."""
    value = ready()
    for _ in range(seconds * 5):
        if value:
            break
        page.wait_for_timeout(200)
        value = ready()
    return value


def check_list(page, check, where):
    """A row starts to the right of its group, and no column is cut."""
    left, icon, cut = page.evaluate(
        """() => {
          const x = (s) => document.querySelector(s).getBoundingClientRect().left;
          const list = document.querySelector(".containers-list");
          const cut = [...list.querySelectorAll(".containers-head, .container-row")].some(
            (row) => row.scrollWidth > row.clientWidth);
          return [x(".container-dot"), x(".container-group .bi"), cut || list.scrollWidth > list.clientWidth];
        }"""
    )
    check(f"{where} a row is inside its group", left > icon, f"{left} {icon}")
    check(f"{where} no column of the list is cut", not cut)


def check_log_box(page, check, shots):
    """The log scrolls in its own box, at its end, and the pane expands over the list."""
    page.wait_for_timeout(300)
    scrolls, at_end, pane_scrolls = page.evaluate(
        """() => {
          const log = document.querySelector(".containers-log");
          const pane = document.querySelector(".containers-detail");
          const left = log.scrollHeight - log.scrollTop - log.clientHeight;
          return [log.scrollHeight > log.clientHeight, left <= 4, pane.scrollHeight > pane.clientHeight];
        }"""
    )
    check("h the log scrolls in its own box", scrolls and not pane_scrolls, f"{scrolls} {pane_scrolls}")
    check("h Follow keeps the log at its end", at_end)
    widths = lambda: page.evaluate(  # noqa: E731
        "() => ['.containers-detail', '.containers-view'].map((s) => document.querySelector(s).clientWidth)"
    )
    page.locator(".containers-detail-wide").click()
    pane, tab = widths()
    check("h the pane expands over the list", pane == tab, f"{pane} {tab}")
    page.screenshot(path=str(shots / "containers-logs-wide.png"))
    page.locator(".containers-detail-wide").click()
    pane, tab = widths()
    check("h and the list comes back", pane < tab, f"{pane} {tab}")
    page.wait_for_timeout(300)
    left = page.evaluate(
        """() => {
          const log = document.querySelector(".containers-log");
          return log.scrollHeight - log.scrollTop - log.clientHeight;
        }"""
    )
    check("h and the log is still at its end", left <= 4, str(left))


def check_log_search(page, check, shots):
    """The search marks its words and goes to a match; the earlier lines come above."""
    count = page.locator(".containers-logs-count")
    check("h a long log starts at 500 lines", until(page, lambda: "500" <= count.inner_text() < "60"), count.inner_text())
    field = page.locator(".containers-logs-search")
    field.fill("/start/650 ")
    found = page.locator(".containers-logs-found")
    check("h the search finds the line", found.inner_text() == "1 of 1", found.inner_text())
    seen = lambda: page.evaluate(  # noqa: E731
        """() => {
          const box = document.querySelector(".containers-log").getBoundingClientRect();
          const line = document.querySelector(".containers-log-line.current")?.getBoundingClientRect();
          const words = [...(CSS.highlights.get("containers-log-match") ?? [])].map(String);
          return [line !== undefined && line.top >= box.top && line.bottom <= box.bottom, words, line?.top];
        }"""
    )
    shows, words, top = seen()
    check("h and it shows, with its words marked", shows and words == ["/start/650 "], f"{shows} {words}")
    page.screenshot(path=str(shots / "containers-logs-search.png"))
    page.locator(".containers-logs-earlier").click()
    log = page.locator(".containers-log")
    earlier = until(page, lambda: "GET /start/1 200" in log.text_content())
    check("h the earlier lines come", earlier, count.inner_text())
    check("h and the button goes", not page.locator(".containers-logs-earlier").is_visible())
    page.wait_for_timeout(300)
    # A line that the container printed meanwhile moves the text by its own height.
    moved = page.evaluate(
        """(top) => {
          const line = [...document.querySelectorAll(".containers-log-line")].find((l) => l.textContent.includes("/start/650 "));
          return Math.abs(line.getBoundingClientRect().top - top);
        }""", top
    )
    check("h and the reader stays at the line", moved < 80, str(moved))
    field.press("Escape")
    check("h Escape clears the search", field.input_value() == "" and found.inner_text() == "")
    page.locator(".containers-logs-follow").check()


def check_wrap(page, check, shots):
    """A line stays in one row until Wrap is on. A width of 200 px makes every line long."""
    sizes = lambda: page.evaluate(  # noqa: E731
        """() => {
          const log = document.querySelector(".containers-log");
          log.style.maxWidth = "200px";
          const left = log.scrollHeight - log.scrollTop - log.clientHeight;
          const high = log.querySelector(".containers-log-line:last-child").clientHeight;
          return [log.scrollWidth > log.clientWidth, high, left <= 4];
        }"""
    )
    sizes()
    page.wait_for_timeout(300)
    sideways, one_row, at_end = sizes()
    check("h a long line does not wrap", sideways and at_end, f"{sideways} {at_end}")
    page.locator(".containers-logs-wrap").check()
    page.wait_for_timeout(300)
    sideways, high, at_end = sizes()
    check("h Wrap puts it in more rows", not sideways and high > one_row, f"{sideways} {one_row} {high}")
    check("h and Follow stays at the end", at_end)
    page.locator(".containers-logs-wrap").uncheck()
    page.locator(".containers-logs-search").fill("ms")
    page.wait_for_timeout(300)
    seen = page.evaluate(
        """() => {
          const log = document.querySelector(".containers-log");
          const box = log.getBoundingClientRect();
          const line = log.querySelector(".containers-log-line.current");
          const word = [...CSS.highlights.get("containers-log-match")].find((r) => line.contains(r.startContainer));
          const at = word.getBoundingClientRect();
          return [log.scrollLeft, at.left >= box.left && at.right <= box.right];
        }"""
    )
    check("h the search scrolls sideways to its word", seen[1] and seen[0] > 0, str(seen))
    page.screenshot(path=str(shots / "containers-logs-sideways.png"))
    page.locator(".containers-logs-search").press("Escape")
    page.locator(".containers-logs-follow").check()
    page.evaluate("() => { document.querySelector('.containers-log').style.maxWidth = ''; }")


def scenario_detail(page, check, shots):
    select(page, WEB)
    check_list(page, check, "h")
    healthy = until(page, lambda: page.locator(".containers-detail-health").inner_text().strip() == "Healthy")
    check("h the header shows the state and the health", healthy)
    pane = page.locator(".containers-detail").inner_text()
    check("h no value is on the page", "secret-1426" not in pane and "••••••••" in pane)
    check("h the limits are shown", "Memory 128 MB" in pane and re.search(r"CPU 0[.,]5", pane) is not None, pane)
    page.screenshot(path=str(shots / "containers-detail.png"))
    page.locator(".containers-tab-logs").click()
    log = page.locator(".containers-log")
    grown = until(page, lambda: "ERROR duplicate" in log.text_content() and "GET /health" in log.text_content())
    check("h the log has both streams", grown, log.text_content()[-200:])
    check_log_box(page, check, shots)
    check_log_search(page, check, shots)
    page.locator(".containers-logs-times").check()
    until(page, lambda: page.locator(".containers-log-time").count() > 0)
    check("h Time adds the time", page.locator(".containers-log-time").count() > 0)
    page.screenshot(path=str(shots / "containers-logs.png"))
    check_wrap(page, check, shots)
    page.locator(".containers-logs-errors").click()
    text = until(page, lambda: log.text_content() if "GET /health" not in log.text_content() else "")
    check("h Errors keeps the errors only", "ERROR duplicate" in text, text[-200:])
    page.locator(".containers-logs-all").click()


def words_of(buttons):
    """What each button says: an icon has its words in its label or its title."""
    return buttons.evaluate_all("(all) => all.map((one) => one.ariaLabel || one.title || one.innerText.trim())")


def offered(page):
    return words_of(page.locator(".containers-detail-actions > :visible:not(.containers-remove)"))


def scenario_operations(page, check, shots):
    names = lambda: offered(page)  # noqa: E731
    check("i a running one offers these", [n.strip() for n in names()] == ["Restart", "Stop", "Shell"], str(names()))
    page.locator(".containers-action", has_text="Stop").click()
    page.locator(".containers-action", has_text="Stopping").wait_for(state="visible", timeout=5000)
    page.screenshot(path=str(shots / "containers-stopping.png"))
    stopped = until(page, lambda: [n.strip() for n in names()] == ["Start"], 25)
    check("i a stopped one offers Start", stopped, str(names()))
    state = page.locator(".containers-detail-state").inner_text()
    check("i the state changed", state == "Exited", state)
    page.locator(".containers-action", has_text="Start").click()
    check("i and it runs again", until(page, lambda: len(names()) == 3), str(names()))


def open_shell(page, name):
    select(page, name)
    page.locator(".containers-shell").click()
    prompt = until(page, lambda: "#" in screen(page))
    page.locator(".session-window.tab-shown .session-body").click()
    return prompt


def type_line(page, text):
    page.keyboard.type(text)
    page.keyboard.press("Enter")


def desk_text(page):
    """The desk of the daemon, as text."""
    return page.evaluate("() => fetch('/api/desk').then((r) => r.text())")


def scenario_shell(page, check, shots, engine, wait_ready):
    """`engine` is the program and the name of a container of the check."""
    program, name = engine
    check(f"j {program}: the shell has a prompt", open_shell(page, name), screen(page)[-300:])
    title = page.locator(".tab.active .tab-title").inner_text()
    check(f"j {program}: its tab has the name", title == f"{name} · shell", title)
    type_line(page, "KEPT=$((1400+26)); sleep 4242 & echo ready-$KEPT")
    check(f"j {program}: it answers", until(page, lambda: "ready-1426" in screen(page)), screen(page)[-300:])
    running = of_shells(program, name)
    check(f"j {program}: its processes run", running == ["sh", "sleep 4242"], str(running))
    page.screenshot(path=str(shots / f"shell-tab{'' if program == 'docker' else '-' + program}.png"))

    page.reload()
    wait_ready(page)
    tab = page.locator(SHELL_TAB, has_text=f"{name} · shell")
    tab.wait_for(state="visible", timeout=15000)
    check(f"j {program}: a reload shows one tab of it", tab.count() == 1)
    stage = page.locator("#stage .session-window").count()
    check(f"j {program}: and no window on the canvas", stage == 0, str(stage))
    tab.click()
    page.locator(".session-window.tab-shown .session-body").click()
    type_line(page, "echo again-$KEPT")
    check(f"j {program}: it is the same shell", until(page, lambda: "again-1426" in screen(page)), screen(page)[-300:])
    desk = desk_text(page)
    windows = json.loads(desk).get("windows", [])
    check(f"j {program}: the desk has no record of it", windows == [] and "shell" not in desk, desk[:300])

    with page.expect_response(lambda r: "/api/sessions/close" in r.url) as closed:
        tab.locator(".tab-close").click()
    started = time.monotonic()
    check(f"j {program}: the daemon closes the session", closed.value.status == 200, str(closed.value.status))
    check(f"j {program}: the tab is gone", tab.count() == 0)
    gone = until(page, lambda: not of_shells(program, name), 20)
    took = f"{time.monotonic() - started:.1f} s, {processes(program, name)}"
    check(f"j {program}: closing the tab leaves no process of it", gone, took)


def scenario_two_shells(page, check, engine):
    """Two shells in one container: the end of one leaves the other alive."""
    program, name = engine
    jobs = ("sleep 5151", "sleep 5252")
    tabs = page.locator(SHELL_TAB, has_text=f"{name} · shell")
    for job in jobs:
        page.locator('.rail button[title="Containers"]').click()
        open_shell(page, name)
        type_line(page, f"{job} & echo ready-$((1400+26))")
        until(page, lambda: "ready-1426" in screen(page))
    alive = lambda: [args for args in processes(program, name) if args == "sh" or args in jobs]  # noqa: E731
    check(f"j {program}: two shells run", sorted(alive()) == ["sh", "sh", *jobs], str(alive()))
    tabs.nth(1).locator(".tab-close").click()
    until(page, lambda: jobs[1] not in alive(), 20)
    # The script counts for one more second after its kill.
    page.wait_for_timeout(2000)
    check(f"j {program}: closing one tab leaves the other shell", sorted(alive()) == ["sh", jobs[0]], str(alive()))
    tabs.first.click()
    page.locator(".session-window.tab-shown .session-body").click()
    type_line(page, "echo still-$((1400+26))")
    check(f"j {program}: and it answers", until(page, lambda: "still-1426" in screen(page)), screen(page)[-300:])
    tabs.first.locator(".tab-close").click()
    check(f"j {program}: then it ends too", until(page, lambda: not alive(), 20), str(processes(program, name)))


def scenario_closed_at_once(page, check, name):
    select(page, name)
    page.locator(".containers-shell").click()
    page.locator(".tab.active .tab-close").click()
    page.wait_for_timeout(6000)
    sessions = page.evaluate("() => fetch('/api/sessions').then((r) => r.json())")
    left = of_shells("docker", name)
    check("j closed at once, it leaves nothing", left == [] and sessions == [], f"{left} {sessions}")


def scenario_exit(page, check, shots, name):
    open_shell(page, name)
    type_line(page, "exit")
    ended = until(page, lambda: "[" in screen(page).splitlines()[-1] and "nded" in screen(page))
    check("j an ended shell says so", ended, screen(page)[-200:])
    buttons = page.locator(".session-window.tab-shown .session-actions button:visible").all_inner_texts()
    new = page.locator(".session-window.tab-shown .session-new").count()
    check("j and offers no start", new == 0, str(buttons))
    page.screenshot(path=str(shots / "shell-ended.png"))
    page.locator(".tab.active .tab-close").click()


def start(page):
    page.locator(".containers-action", has_text="Start").click()


def scenario_errors(page, check, port, shot_of):
    """`shot_of(name)` takes the screenshot of "error-detail" and of "view-logs"."""
    select(page, PORT)
    start(page)
    error = page.locator(".containers-detail-error").first
    error.wait_for(state="visible", timeout=20000)
    said = error.inner_text()
    wanted = "Could not start the container: a port of this container is already in use."
    check("l a port in use is a clear cause", said == wanted, said)
    more = page.locator(".containers-detail .more-detail .btn:visible")
    check("l More detail is closed at first", more.inner_text() == "More detail")
    more.click()
    text = page.locator(".containers-detail .more-detail-text:visible").inner_text()
    check("l it has the text of the engine", port in text and "already" in text, text)
    check("l the button closes it again", more.inner_text() == "Less detail")
    shot_of("error-detail")
    more.click()
    check("l and it closes", page.locator(".containers-detail .more-detail-text:visible").count() == 0)

    if page.locator(".containers-detail .containers-detail-close").is_visible():
        page.locator(".containers-detail .containers-detail-close").click()
    select(page, FAILS)
    page.locator(".containers-detail-tabs .seg-btn", has_text="Overview").click()
    ended = page.locator(".containers-detail-ended")
    code = page.locator(".containers-code-logs:visible")
    code.wait_for(state="visible", timeout=10000)
    check("l an end before this page raises no line", not ended.is_visible())
    start(page)
    shown = until(page, ended.is_visible, 15)
    check("l the end after Start is told", shown and ended.inner_text() == "The container stopped with code 1.")
    shot_of("view-logs")
    page.locator(".containers-view-logs").click()
    log = page.locator(".containers-log")
    lines = until(page, lambda: "cannot read /etc/app.conf" in log.text_content())
    check("l View logs opens the log at its end", lines, log.text_content()[-200:])


def scenario_no_shell(page, check, shots):
    select(page, NO_SHELL)
    page.locator(".containers-shell").click()
    strip = page.locator(".session-window.tab-shown .session-engine-text")
    strip.wait_for(state="visible", timeout=20000)
    strip.locator(".btn").click()
    text = strip.locator(".more-detail-text").inner_text()
    check("l a shell with no `sh` has the text", "sh" in text and "not found" in text, strip.inner_text())
    said = strip.inner_text()
    check("l and says that there is no shell", said.startswith("This container has no shell."), said)
    whole = page.locator(".session-window.tab-shown").inner_text() + screen(page)
    check("l and not that one may still run", "still run" not in whole, whole[-300:])
    page.screenshot(path=str(shots / "shell-error-detail.png"))
    page.locator(".tab.active .tab-close").click()


def scenario_phone(browser, base, check, shots, wait_ready, port):
    context = browser.new_context(viewport={"width": 390, "height": 844}, has_touch=True, is_mobile=True)
    page = context.new_page()
    page.goto(base)
    wait_ready(page)
    page.locator('.rail button[title^="Containers"]').click()
    page.locator(".container-row").first.wait_for(state="visible", timeout=30000)
    # The load comes with the second sample of 5 s.
    page.wait_for_timeout(6500)
    page.screenshot(path=str(shots / "phone-list.png"))
    check_list(page, check, "k")
    select(page, WEB)
    page.wait_for_timeout(500)
    page.screenshot(path=str(shots / "phone-detail.png"))
    page.locator(".containers-tab-logs").click()
    until(page, lambda: "GET /health" in page.locator(".containers-log").text_content())
    page.screenshot(path=str(shots / "phone-logs.png"))
    wide = page.evaluate("() => document.documentElement.scrollWidth")
    check("k nothing is wider than the phone", wide <= 390, str(wide))
    page.locator(".containers-shell").click()
    check("k the shell opens on a phone", until(page, lambda: "#" in screen(page)), screen(page)[-200:])
    page.screenshot(path=str(shots / "phone-shell.png"))
    page.locator(".tab.active .tab-close").click()
    page.locator(".containers-detail .containers-detail-close").click()
    check("k Back returns to the list", until(page, page.locator(".containers-detail").is_hidden))
    scenario_errors(page, check, port, lambda name: page.screenshot(path=str(shots / f"phone-{name}.png")))
    wide = page.evaluate("() => document.documentElement.scrollWidth")
    check("l nothing is wider than the phone", wide <= 390, str(wide))
    context.close()
