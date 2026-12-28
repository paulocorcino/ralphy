"""A container made with `--rm` in the ADE, for `cycle_scenarios.py`: its engine removes it when
it stops. The restart of Docker keeps it. On Podman and on WSL containers a restart is a stop and
then a start, so it is refused before the stop (ADR-0105 D10).
"""

import cycle_scenarios as cycle
import detail_scenarios as detail
import tabs_scenarios as tabs

PART = "-rm"
LINE = "Removed when it stops"
REFUSED = "Could not restart the container: this container is removed when it stops."
GONE = "This container was removed."
RUNS = "trap 'exit 0' TERM; while :; do sleep 1; done"
# What the audit log has of it.
VERBS = ("restart", "stop")


def step_removed(case):
    page, name = case.page, case.named(PART)
    # The volume has no name, so it goes with the container.
    case.objects.create(name, ["--rm", "-v", "/kept"], ["sh", "-c", RUNS], ("run", "-d"))
    of_engine = lambda: case.engine.inspect(name) or {}  # noqa: E731
    first = of_engine()
    case.within(case.want["seconds"], "its row comes by itself", 1, lambda: cycle.row(page, name).count())
    tabs.pick(page, name)
    cycle.view(page, "Overview")
    case.within(10, "Overview says it", LINE, lambda: cycle.fact(page, "Stop"))
    act = lambda label: page.locator(".containers-action", has_text=label).click()  # noqa: E731
    idle = lambda: page.evaluate(f"() => !{cycle.PANE}.working()")  # noqa: E731
    failure = lambda: page.evaluate(f"() => {cycle.PANE}.failure")  # noqa: E731

    act("Restart")
    detail.until(page, idle, 30)
    keeps = case.key == "docker"
    case.check("Restart", "no failure" if keeps else REFUSED, failure() or "no failure")
    now = of_engine()
    case.check("the same container is still there", first["Id"], now.get("Id"))
    case.check("and it runs", True, now.get("State", {}).get("Running"))
    began = lambda one: one.get("State", {}).get("StartedAt")  # noqa: E731
    case.check("it was started again", keeps, began(now) != began(first))
    case.check("the page says that it runs", "Running", cycle.state(page))
    case.shot("removed-when-it-stops")

    act("Stop")
    note = page.locator(".containers-detail > .more-line .containers-detail-note")
    detail.until(page, note.is_visible, 30)
    detail.until(page, idle, 30)
    case.check("the pane says so after Stop", GONE, note.inner_text())
    case.check("and it is no failure", "", failure())
    case.check("the engine removed it", {}, of_engine())
    case.within(case.want["seconds"], "its row goes by itself", 0, lambda: cycle.row(page, name).count())
