"""The end of the life of the container in the ADE, for `cycle_scenarios.py`: the removal,
and what the steps before it left in the audit log, the log and the stores.
"""

import json

import cycle_scenarios as cycle
import removed_scenarios as removed
import tabs_scenarios as tabs


def step_removal(case):
    """With the program of the engine. The removal from the page (phase F) goes here, before
    it, on the `-ends` container: its button, the list before the confirmation, the row that
    goes, and one more verb in `step_traces`."""
    page, name = case.page, case.named()
    tabs.pick(page, name)
    cycle.view(page, "Overview")
    case.objects.remove_main()
    case.within(case.want["seconds"], "the row goes by itself", 0, lambda: cycle.row(page, name).count())
    note = page.locator(".containers-detail > .more-line .containers-detail-note")
    case.within(10, "the open pane says so", "This container was removed.", lambda: note.inner_text())
    case.check("and offers no button", [], cycle.buttons(page))


def step_traces(case):
    main, busy, ends, gone = (case.named(part) for part in ("", "-port", "-ends", removed.PART))
    lines = [json.loads(line) for line in case.daemon.audit()[case.audited:]]
    did = [(e["verb"].rsplit(".", 1)[1], e.get("target")) for e in lines if "engine.container" in (e.get("verb") or "")]
    expected = [("stop", main), ("start", main), ("restart", main), *[("reveal", main)] * 3, ("start", busy), ("start", ends)] + [(verb, gone) for verb in removed.VERBS]
    case.check("one audit line for each operation and reveal", expected, did)
    shells = [e for e in lines if e["event"] == "console_launch"]
    case.check("one audit line for each shell", 2, len(shells))
    case.check("the audit log has no value", False, cycle.MARKER in json.dumps(lines))
    log = case.daemon.log()
    case.check("the log is at the debug level", True, " DEBUG " in log)
    case.check("no file of a store holds the marker", [], case.daemon.holding(cycle.MARKER))
    case.objects.remove()
    case.check("nothing of the check is left in the engine", [], case.objects.left())
    # The page asks `/api/setup`, which a named daemon answers with 401.
    case.check("the page logs no error", [], [e for e in case.errors if "401" not in e])
