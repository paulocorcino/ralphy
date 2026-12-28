"""The life of one container in the ADE, step by step, for `wb_containers_cycle.py`.

Each step is a function of a `Case`: one engine, one page, and the container of the check. The
expected value of each line is written in the call, before the page is read. A step that fails
does not stop the ones after it. `EXPECTED` holds what differs between the engines.

The container writes one numbered line a second and counts its starts in its volume, so a line
that is lost, twice or out of order shows. On TERM it waits 2 s and writes a last line.
"""

import json
import re
import traceback
from dataclasses import dataclass, field
from datetime import datetime

import detail_scenarios as detail
import removed_scenarios as removed
import tabs_scenarios as tabs

MARKER = tabs.MARKER
MASK = "\u2022" * 8
DASH = "\u2014"
VARIABLE = "CHECK_MARKER"
CHANGED = "/tmp/changed-1426"
SCRIPT = (
    "n=$(cat /data/boots 2>/dev/null || echo 0); n=$((n+1)); echo $n > /data/boots; "
    f"touch {CHANGED}; nc -lk -p 8080 -e echo port-1426 & "
    "i=0; trap 'sleep 2; echo boot $n last line; exit 0' TERM; "
    "while :; do i=$((i+1)); "
    "if [ $((i%5)) -eq 0 ]; then echo boot $n line $i ERROR >&2; else echo boot $n line $i; fi; "
    "j=0; while [ $j -lt $((i%7*4000)) ]; do j=$((j+1)); done; sleep 1; done"
)
ENDS = "echo third line 1; echo cannot go on >&2; sleep 1; exit 3"
IN_USE = "Could not start the container: a port of this container is already in use."
LIMITED = "This engine does not give the load of its containers."
PANE = "Alpine.$data(document.querySelector('.containers-detail'))"
STATS = "Alpine.$data(document.querySelector('.containers-stats'))"
JOB = "sleep 777"
LINE = re.compile(r"boot (\d+) (?:line (\d+)|last line)")

# `page_daemon`: the container is on the daemon of the page, so its web port has "Open".
# `seconds`: the longest time in which a change by another program shows (ADR-0105 D7: a
# limited engine is read every 30 s).
EXPECTED = {
    "docker": {"image": "alpine:latest", "limited": False, "page_daemon": True, "seconds": 10},
    "wslc": {"image": "alpine:latest", "limited": False, "page_daemon": True, "seconds": 10},
    "podman": {
        "image": "docker.io/library/alpine:latest", "limited": True, "page_daemon": False,
        "seconds": 40,
    },
}
# Saves the text of each answer, so that a value can be looked for in all of them.
WATCH = """() => {
  window.__answers = [];
  window.__copied = [];
  const real = window.fetch;
  window.fetch = async (...args) => {
    const reply = await real(...args);
    const asked = `${args[0]?.url ?? args[0]} ${args[1]?.body ?? ""}`;
    reply.clone().text().then((text) => window.__answers.push({ asked, text }), () => {});
    return reply;
  };
  // The clipboard of the person stays as it is.
  navigator.clipboard.writeText = async (text) => { window.__copied.push(text); };
}"""


@dataclass
class Case:
    """One engine and what the check made in it. `daemon` reads the store of the daemon that
    runs the operations: `.audit()`, `.holding(text)` and `.log()`."""

    engine: object
    page: object
    board: object
    objects: object
    shots: object
    daemon: object
    ports: tuple
    errors: list
    frames: list = field(default_factory=list)
    audited: int = 0

    @property
    def key(self):
        return self.engine.key

    @property
    def want(self):
        return EXPECTED[self.key]

    def named(self, part=""):
        return f"ralphy-check-cycle-{self.key}{part}"

    def check(self, what, expected, actual, ok=None):
        self.board.check(self.key, what, expected, actual, ok)

    def within(self, seconds, what, expected, read):
        """The value of `read` becomes `expected` within the time."""
        detail.until(self.page, lambda: read() == expected, seconds)
        self.check(f"{what} (within {seconds} s)", expected, read())

    def shot(self, name):
        self.page.screenshot(path=str(self.shots / f"cycle-{self.key}-{name}.png"))


def watch(page):
    """Keeps every answer of the daemon that the page gets: the returned list has the frames."""
    frames = []
    page.add_init_script(f"({WATCH})()")
    page.on("websocket", lambda ws: ws.on("framereceived", lambda data: frames.append(data)))
    return frames


def answers_with(page, frames, value):
    """What brought `value` to the page: the requests, and the frames of the socket."""
    asked = page.evaluate(
        "(v) => window.__answers.filter((a) => a.text.includes(v)).map((a) => a.asked)", value
    )
    raw = value.encode()
    held = [f for f in frames if raw in (f if isinstance(f, bytes) else f.encode())]
    return asked + ["a frame of the socket"] * len(held)


def in_page(page, value):
    """Whether the DOM or a storage of the page holds `value`."""
    return page.evaluate(
        """(v) => [document.documentElement.outerHTML, JSON.stringify({ ...localStorage }),
          JSON.stringify({ ...sessionStorage })].some((text) => text.includes(v))""",
        value,
    )


def row(page, name):
    return page.locator(f".container-row:has(.container-name:text-is('{name}'))")


def view(page, name):
    page.locator(".containers-detail-tabs .seg-btn", has_text=name).click()


def state(page):
    return page.locator(".containers-detail-state").inner_text()


def fact(page, label):
    """The text of a property of Overview, also while another tab shows."""
    return page.evaluate(f"(l) => {PANE}.facts().find((f) => f.label === l)?.text ?? ''", label)


def buttons(page):
    return [n.strip() for n in page.locator(".containers-detail-actions .btn:visible").all_inner_texts()]


def log_lines(page):
    return page.locator(".containers-log-line").all_text_contents()


def faults(lines):
    """What is wrong with the numbers of the log: lines lost, twice or out of order."""
    found, boot, at = [], 0, None
    for text in lines:
        match = LINE.fullmatch(text.replace(" ERROR", ""))
        if match is None:
            found.append(f"not a line of the check: {text}")
            continue
        now, number = int(match[1]), match[2]
        if now != boot:
            if now != boot + 1 or number != "1" or (boot and at is not None):
                found.append(f"after boot {boot} line {at}: {text}")
            boot, at = now, 1
        elif at is None or (number is not None and int(number) != at + 1):
            found.append(f"after boot {boot} line {at}: {text}")
        else:
            at = None if number is None else at + 1
    return found


def shell_opens(case, when):
    """A shell from the page answers, and its tab closes. After Restart, `step_shell` does it."""
    page = case.page
    prompt = detail.open_shell(page, case.named())
    case.check(f"the shell has a prompt {when}", True, bool(prompt))
    detail.type_line(page, "echo open-$((1400+26))")
    case.check(f"it answers {when}", True, bool(detail.until(page, lambda: "open-1426" in detail.screen(page))))
    page.locator(".tab.active .tab-close").click()
    page.locator('.rail button[title="Containers"]').click()


def step_created(case):
    page, name = case.page, case.named()
    case.check("no row before", 0, row(page, name).count())
    case.objects.main(name, SCRIPT, case.ports, (VARIABLE, MARKER))
    case.within(case.want["seconds"], "its row comes by itself", 1, lambda: row(page, name).count())
    web, base = case.ports
    cell = lambda part: row(page, name).locator(f".container-{part}").inner_text()  # noqa: E731
    # An engine makes the container first and starts it after that: two lists.
    case.within(case.want["seconds"], "the row says Up", True, lambda: cell("status").startswith("Up"))
    case.check("the row has the ports", {f"{web}\u21928080", f"{base}\u21925432"}, set(cell("ports").split(", ")))
    case.check("its published port answers", "port-1426", case.engine.reach(web))
    tabs.pick(page, name)
    case.within(10, "the state", "Running", lambda: state(page))
    case.check("the image", case.want["image"], fact(page, "Image"))


def step_load(case):
    cells = lambda: [  # noqa: E731
        row(case.page, case.named()).locator(one).inner_text()
        for one in (".container-cpu-value", ".container-memory")
    ]
    if case.want["limited"]:
        # Two samples of 5 s would have come.
        case.page.wait_for_timeout(11000)
        case.check("the cells of an engine with no load", [DASH, DASH], cells())
        tag = case.page.locator(".container-engine", has_text="Podman").locator(".badge").all_inner_texts()
        case.check("the engine has its tag", ["limited"], tag)
        return
    shown = lambda: bool(re.fullmatch(r"\d+\.\d %", cells()[0]) and re.fullmatch(r"[\d.]+ [KMG]B", cells()[1]))  # noqa: E731
    detail.until(case.page, shown, 20)
    case.check("CPU and memory are numbers (within 20 s)", "<n.n %> <n MB>", cells(), shown())


def step_overview(case):
    page = case.page
    tabs.pick(page, case.named())
    view(page, "Overview")
    names = page.locator(".containers-env-name").all_inner_texts()
    values = page.locator(".containers-env-value").all_inner_texts()
    case.check("the value of the variable is a mark", MASK, dict(zip(names, values)).get(VARIABLE))
    command = fact(page, "Command")
    case.check("the arguments are a mark", f"sh {MASK}", command)
    case.check("the page does not hold the marker", False, in_page(page, MARKER))
    case.check("no answer holds the marker", [], answers_with(page, case.frames, MARKER))
    case.shot("detail")


def step_logs(case):
    page = case.page
    view(page, "Logs")
    detail.until(page, lambda: len(log_lines(page)) > 0)
    history = log_lines(page)
    case.check("the history starts with the first line", "boot 1 line 1", history[0])
    page.wait_for_timeout(7000)
    lines = log_lines(page)
    case.check("new lines come (more than 4 in 7 s)", ">= 5 more", len(lines) - len(history), len(lines) - len(history) >= 5)
    case.check("none lost, twice or out of order", [], faults(lines))
    page.locator(".containers-logs-errors").click()
    errors = log_lines(page)
    fives = [f"boot 1 line {n} ERROR" for n in range(5, 5 * len(errors) + 1, 5)]
    case.check("Errors has each fifth line only", fives, errors, bool(errors) and errors == fives)
    page.locator(".containers-logs-all").click()
    case.check("All has all of them again", [], faults(log_lines(page)))


def step_operations(case):
    page, name = case.page, case.named()
    act = lambda label: page.locator(".containers-action", has_text=label).click()  # noqa: E731
    last = lambda boot: log_lines(page).count(f"boot {boot} last line")  # noqa: E731
    first = page.evaluate(f"() => {PANE}.detail.started")
    act("Stop")
    page.wait_for_timeout(300)
    doing = buttons(page)
    case.check("Stop says that it works", "Stopping\u2026 or Start", doing, "Stopping\u2026" in doing or doing == ["Start"])
    case.within(20, "the state after Stop", "Exited", lambda: state(page))
    case.within(10, "the last line of the trap is in the log, once", 1, lambda: last(1))
    case.check("Exited with code 0", "Exit code 0", fact(page, "Ended").split(" \u00b7 ")[0])
    case.check("the engine says the same code", 0, case.engine.inspect(name)["State"]["ExitCode"])
    act("Start")
    case.within(20, "the state after Start", "Running", lambda: state(page))
    case.within(15, "the log follows again", True, lambda: "boot 2 line 4" in log_lines(page))
    case.check("the lines of both starts are in order", [], faults(log_lines(page)))
    case.check("its published port answers after Start", "port-1426", case.engine.reach(case.ports[0]))
    shell_opens(case, "after Start")
    act("Restart")
    case.within(20, "the last line of the trap is there again, once", 1, lambda: last(2))
    case.within(15, "the log follows after Restart", True, lambda: "boot 3 line 3" in log_lines(page))
    case.within(5, "the state after Restart", "Running", lambda: state(page))
    case.check("the page tells no failure", "", page.evaluate(f"() => {PANE}.failureText || {PANE}.failure"))
    case.check("the lines of all starts are in order", [], faults(log_lines(page)))
    case.check("its published port answers after Restart", "port-1426", case.engine.reach(case.ports[0]))
    usable = case.engine.usable(name)
    case.check("the engine's own program can still use the container", True, usable)
    began = datetime.fromisoformat(re.sub(r"\.\d+", "", case.engine.inspect(name)["State"]["StartedAt"]).replace("Z", "+00:00"))
    now, here = page.evaluate(f"() => {PANE}.detail.started"), began.astimezone()
    case.check("the start time is the new one of the engine", int(began.timestamp()), now)
    case.check("it is later than the first one", f"> {first}", now, now > first)
    view(page, "Overview")
    case.check("Overview shows it", f"{here.day} {here:%b %Y, %H:%M}", fact(page, "Started"))
    if not usable:
        # So that the steps after this one say something of their own.
        case.engine.recover(name)
        page.wait_for_timeout(case.want["seconds"] * 1000)


def step_shell(case):
    page, name = case.page, case.named()
    before = sorted(case.engine.processes(name))
    prompt = detail.open_shell(page, name)
    case.check("the shell has a prompt", True, bool(prompt))
    detail.type_line(page, f"{JOB} & echo ready-$((1400+26))")
    case.check("it answers", True, bool(detail.until(page, lambda: "ready-1426" in detail.screen(page))))
    ours = lambda: sorted(p for p in case.engine.processes(name) if p in ("sh", "bash", JOB))  # noqa: E731
    case.check("its processes run", ["sh", JOB], ours())
    page.locator(".tab.active .tab-close").click()
    case.within(20, "no process of it is left", [], ours)
    # The cleanup of the daemon is a process too, of about 3 s.
    case.within(10, "the container has the processes from before", before, lambda: sorted(case.engine.processes(name)))
    page.locator('.rail button[title="Containers"]').click()


def step_stats(case):
    page = case.page
    tabs.pick(page, case.named())
    tabs.tab(page, "stats")
    note = page.locator(".containers-stats-note")
    if case.want["limited"]:
        case.within(10, "Stats says why", LIMITED, lambda: note.inner_text())
        case.check("and shows no number", 0, page.locator(".containers-tile:visible").count())
        case.shot("stats")
        return
    page.locator(".containers-tile").first.wait_for(state="visible", timeout=20000)
    # The first sample after the tab comes back has no CPU: it needs two.
    number = lambda text: bool(re.fullmatch(r"\d+\.\d %", text))  # noqa: E731
    first = page.locator(".containers-tile-value").first
    case.within(12, "the CPU is a number", True, lambda: number(first.inner_text()))
    seen = []
    for _ in range(6):
        seen.append(page.locator(".containers-tile-value").all_inner_texts())
        page.wait_for_timeout(5000)
    cpu = [one[0] for one in seen]
    case.check("the CPU moves (30 s)", "2 or more values", cpu, len(set(cpu)) >= 2)
    case.check("each CPU stays a number", True, all(number(one) for one in cpu))
    points = page.evaluate(f"() => {STATS}.points().length")
    case.check("the chart has points", ">= 6", points, points >= 6)
    painted = page.locator(".containers-load-chart canvas").evaluate(
        "(c) => c.getContext('2d').getImageData(0, 0, c.width, c.height).data.some((v) => v > 0)"
    )
    case.check("the chart is drawn", True, painted)
    case.shot("stats")


def step_origin(case):
    page = case.page
    tabs.pick(page, case.named())
    tabs.tab(page, "origin")
    page.locator(".containers-run").wait_for(state="visible", timeout=30000)
    run = page.locator(".containers-run-text").inner_text()
    case.check("the run command names the variable", True, f"{VARIABLE}=" in run)
    case.check("it is one of the engine's program", f"{case.key} run ", run[: len(case.key) + 5])
    bound = {f"127.0.0.1:{port}:{inside}" for port, inside in zip(case.ports, (8080, 5432))}
    case.check("it has the published ports", bound, set(re.findall(r"-p (\S+)", run)))
    rebuilt = page.locator(".containers-rebuilt-lines").inner_text()
    case.check("the Dockerfile is rebuilt", "a CMD line with /bin/sh", rebuilt, "CMD" in rebuilt and "/bin/sh" in rebuilt)
    changes = page.locator(".containers-changed").inner_text()
    case.check("the changed file is listed", True, CHANGED in changes)
    case.check("the page does not hold the marker", False, in_page(page, MARKER))
    asked = page.evaluate("() => window.__answers.map((a) => a.asked)")
    for route in ("/api/containers", "/api/containers/detail", "/api/containers/origin"):
        read = [a for a in asked if a.split("?")[0].split(" ")[0].endswith(route)]
        case.check(f"the answers of {route} were looked at", True, bool(read))
    case.check("no answer holds the marker", [], answers_with(page, case.frames, MARKER))


def step_network(case):
    page, (web, base) = case.page, case.ports
    tabs.tab(page, "network")
    page.locator(".containers-nets").wait_for(state="visible", timeout=30000)
    cells = page.locator(".containers-ports tbody tr").evaluate_all(
        "(rows) => rows.map((r) => [...r.cells].slice(0, 3).map((c) => c.textContent).join(' '))"
    )
    ports = {f"127.0.0.1:{web} 8080 tcp", f"127.0.0.1:{base} 5432 tcp"}
    case.check("the published ports", ports, set(cells))
    nets = page.locator(".containers-nets tbody tr td:first-child").all_inner_texts()
    case.check("the network", [case.named("-net")], nets)
    near = [text.split(" \u00b7 ")[0] for text in page.locator(".containers-neighbors li").all_inner_texts()]
    case.check("the neighbor", [case.named("-neighbor")], near)
    of = lambda port: page.locator(".containers-ports tbody tr", has_text=f"127.0.0.1:{port}")  # noqa: E731
    if not (of(web).count() and of(base).count()):
        case.check("Open and Copy address were tried", True, False)
        return
    here = case.want["page_daemon"]
    action = of(web).locator(".containers-port-action > :visible").all_inner_texts()
    wanted = ["Open", "Copy address"] if here else ["Copy address"]
    case.check("the actions of the web port", wanted, [a.strip() for a in action])
    if here:
        case.check("Open goes to it", f"http://localhost:{web}", of(web).locator("a").get_attribute("href"))
    of(base).locator(".containers-port-copy").click()
    page.wait_for_timeout(300)
    case.check("Copy address gives the published address", [f"127.0.0.1:{base}"], page.evaluate("() => window.__copied"))


def shows(page):
    page.locator(".containers-show-values").click()
    page.locator(".containers-hide-values").wait_for(state="visible", timeout=15000)


def step_values(case):
    page = case.page
    tabs.pick(page, case.named())
    view(page, "Overview")
    held = lambda: in_page(page, MARKER)  # noqa: E731
    shows(page)
    case.check("Show values shows the marker", 1, page.locator(".containers-env-value").all_inner_texts().count(MARKER))
    page.locator(".containers-hide-values").click()
    case.within(2, "Hide values takes it away", False, held)
    shows(page)
    view(page, "Logs")
    case.within(2, "another tab takes it away", False, held)
    view(page, "Overview")
    case.check("and it stays away", False, held())
    shows(page)
    tabs.pick(page, case.named("-neighbor"))
    case.within(2, "another container takes it away", False, held)
    tabs.pick(page, case.named())
    case.check("and it stays away", False, held())
    kept = page.evaluate(f"() => {PANE}.values")
    case.check("the page keeps no value", None, kept)
    asked = answers_with(page, case.frames, MARKER)
    reveals = [a for a in asked if "engine.container.reveal" in a]
    case.check("only the three reveals brought it", (3, 0), (len(reveals), len(asked) - len(reveals)))


def step_errors(case):
    page, used = case.page, case.ports[0]
    busy, ends = case.named("-port"), case.named("-ends")
    case.objects.create(busy, ["-p", f"127.0.0.1:{used}:80"], ["sleep", "600"])
    case.objects.create(ends, [], ["sh", "-c", ENDS])
    case.within(case.want["seconds"], "both rows come by themselves", 2, lambda: row(page, busy).count() + row(page, ends).count())
    tabs.pick(page, busy)
    page.locator(".containers-action", has_text="Start").click()
    said = page.locator(".containers-detail-error").first
    detail.until(page, said.is_visible, 25)
    case.check("a used port has a short cause", IN_USE, said.inner_text())
    more = page.locator(".containers-detail .more-detail .btn:visible")
    if more.count():
        more.first.click()
    text = page.locator(".containers-detail .more-detail-text:visible").all_inner_texts()
    case.check("More detail has the text of the engine", f"a text with {used}", text, any(str(used) in t for t in text))
    tabs.pick(page, ends)
    view(page, "Overview")
    page.locator(".containers-action", has_text="Start").click()
    ended = page.locator(".containers-detail-ended")
    detail.until(page, ended.is_visible, 20)
    case.check("a bad end is told", "The container stopped with code 3.", ended.inner_text())
    case.check("Overview has the code", "Exit code 3", fact(page, "Ended").split(" \u00b7 ")[0])
    page.locator(".containers-view-logs").click()
    detail.until(page, lambda: len(log_lines(page)) >= 2)
    case.check("View logs opens its lines", ["cannot go on", "third line 1"], sorted(log_lines(page)))


def step_removal(case):
    """With the program of the engine. The removal from the page (phase F) goes here, before
    it, on the `-ends` container: its button, the list before the confirmation, the row that
    goes, and one more verb in `step_traces`."""
    page, name = case.page, case.named()
    tabs.pick(page, name)
    view(page, "Overview")
    case.objects.remove_main()
    case.within(case.want["seconds"], "the row goes by itself", 0, lambda: row(page, name).count())
    note = page.locator(".containers-detail > .more-line .containers-detail-note")
    case.within(10, "the open pane says so", "This container was removed.", lambda: note.inner_text())
    case.check("and offers no button", [], buttons(page))


def step_traces(case):
    main, busy, ends, gone = (case.named(part) for part in ("", "-port", "-ends", removed.PART))
    lines = [json.loads(line) for line in case.daemon.audit()[case.audited:]]
    did = [(e["verb"].rsplit(".", 1)[1], e.get("target")) for e in lines if "engine.container" in (e.get("verb") or "")]
    expected = [("stop", main), ("start", main), ("restart", main), *[("reveal", main)] * 3, ("start", busy), ("start", ends)] + [(verb, gone) for verb in removed.VERBS]
    case.check("one audit line for each operation and reveal", expected, did)
    shells = [e for e in lines if e["event"] == "console_launch"]
    case.check("one audit line for each shell", 2, len(shells))
    case.check("the audit log has no value", False, MARKER in json.dumps(lines))
    log = case.daemon.log()
    case.check("the log is at the debug level", True, " DEBUG " in log)
    case.check("no file of a store holds the marker", [], case.daemon.holding(MARKER))
    case.objects.remove()
    case.check("nothing of the check is left in the engine", [], case.objects.left())
    # The page asks `/api/setup`, which a named daemon answers with 401.
    case.check("the page logs no error", [], [e for e in case.errors if "401" not in e])


STEPS = [
    ("1 created", step_created), ("2 load", step_load), ("3 overview", step_overview),
    ("4 logs", step_logs), ("5 operations", step_operations), ("6 shell", step_shell),
    ("7 stats", step_stats), ("7 origin", step_origin), ("7 network", step_network),
    ("8 values", step_values), ("9 errors", step_errors),
    ("9 with --rm", removed.step_removed), ("10 removal", step_removal), ("11 traces", step_traces),
]


def run(case):
    for name, step in STEPS:
        case.board.step = name
        try:
            step(case)
        except Exception as problem:  # noqa: BLE001 - the steps after it still run
            at = [f for f in traceback.extract_tb(problem.__traceback__) if f.filename == __file__][-1]
            case.check(f"the step ends ({at.name}:{at.lineno})", "no exception", str(problem).splitlines()[0])
