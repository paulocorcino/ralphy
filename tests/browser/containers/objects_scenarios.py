"""The scenarios of the Images, Volumes and Networks lists, for `wb_containers_1426.py`.

Scenario u  the header counts the four lists, and each list has that many rows, the
            Docker ones as many as Docker says
Scenario v  "Unused" keeps the image and the volume that no container uses
Scenario w  an image shows its layers and what uses it
Scenario x  "Measure sizes" fills the sizes; a volume shows what mounts it
Scenario y  a network shows each container's address and aliases
Scenario z  the three lists on a phone: the name and one number, and the pane covers it

It opens only objects of the check; the others are read in the lists.
"""

LISTS = "Alpine.$data(document.querySelector('.containers-object-list'))"
LAYERS = "ralphy-check-layers:1426"
SPARE_IMAGE = "ralphy-check-unused:1426"
DATA = "ralphy-check-data"
SPARE = "ralphy-check-spare"
NET = "ralphy-check-net"
DASH = "\u2014"


def make_spares(objects):
    """An image and a volume that no container uses."""
    objects.volumes.append(objects.docker("volume", "create", *objects.labels(), SPARE))
    objects.build(SPARE_IMAGE, objects.folders[1], "ralphy.check.spare=1")


def sections(page):
    """[title, [[name, cell text…]…]] of each engine of the list on screen."""
    return page.evaluate(
        f"""() => {LISTS}.sections().map((s) => [s.title, s.rows.map((r) =>
            [r.name, ...r.cells.map((c) => c.text || c.chips.map((x) => x.text).join(' '))])])"""
    )


def names(page):
    return [row[0] for _, rows in sections(page) for row in rows]


def row_of(page, name):
    found = [row for _, rows in sections(page) for row in rows if row[0].startswith(name)]
    return found[0] if found else None


def show(page, kind):
    page.locator(".containers-lists .seg-btn", has_text=kind.capitalize()).click()
    page.wait_for_function(f"(kind) => {LISTS}.replies[kind] !== undefined", arg=kind, timeout=60000)
    page.locator(".containers-object-row").first.wait_for(state="visible", timeout=15000)


def choose(page, name):
    close = page.locator(".containers-object-detail .containers-detail-close")
    if page.viewport_size["width"] < 700 and close.is_visible():
        close.click()
    page.locator(f".containers-object-row:has(.containers-object-name:text-is('{name}'))").first.click()
    drawn = ".containers-object-detail tbody tr:visible, .containers-member:visible"
    page.locator(drawn).first.wait_for(state="visible", timeout=15000)


def pane_text(page):
    return page.locator(".containers-object-detail").inner_text()


def shot(page, shots, name):
    page.screenshot(path=str(shots / f"{name}.png"))


def scenario_counts(page, check, docker):
    page.wait_for_function(
        "() => [...document.querySelectorAll('.containers-lists .seg-btn')]"
        ".filter((b) => / \\d+$/.test(b.textContent)).length === 4",
        timeout=30000,
    )
    labels = page.locator(".containers-lists .seg-btn").all_inner_texts()
    check("u the header counts the four lists", len(labels) == 4, str(labels))
    totals = {label.split()[0]: int(label.split()[1]) for label in labels}
    engine = {
        "Volumes": docker("volume", "ls", "-q"),
        "Networks": docker("network", "ls", "-q"),
        "Images": "",
    }
    for kind in ("Images", "Volumes", "Networks"):
        show(page, kind.lower())
        per = [(title, len(rows)) for title, rows in sections(page)]
        check(f"u {kind} has as many rows as its number", sum(n for _, n in per) == totals[kind], f"{totals[kind]} {per}")
        if engine[kind]:
            check(f"u {kind} has the rows of Docker", len(engine[kind].split()) in [n for _, n in per], str(per))


def scenario_unused(page, check, shots, kind, kept, dropped):
    show(page, kind)
    shot(page, shots, kind)
    page.locator(".containers-unused .seg-btn", has_text="Unused").click()
    left = names(page)
    check(f"v Unused keeps the spare of {kind}", any(n.startswith(kept) for n in left), str(left))
    check(f"v and drops the used one of {kind}", not any(n.startswith(dropped) for n in left), str(left))
    shot(page, shots, f"{kind}-unused")
    page.locator(".containers-unused .seg-btn", has_text="All").click()


def scenario_image(page, check, shots, prefix):
    show(page, "images")
    choose(page, LAYERS)
    text = pane_text(page)
    check("w an image shows its layers", "FROM alpine" in text or "CMD" in text, text[:600])
    check("w and what uses it", "ralphy-check-reporter" in text and "Used by 1 container" in text, text[:600])
    shot(page, shots, f"{prefix}image-pane")


def scenario_sizes(page, check, shots, prefix):
    show(page, "volumes")
    before = row_of(page, DATA)
    note = page.locator(".containers-measure-note")
    note.scroll_into_view_if_needed()
    said = page.evaluate(
        """() => new Promise((done) => {
          document.querySelector('.containers-measure-sizes').click();
          setTimeout(() => done(document.querySelector('.containers-measure-note').textContent), 0);
        })"""
    )
    check("x the line names the engine it waits for", said.startswith("Reading the sizes of "), said)
    page.wait_for_function(f"() => !{LISTS}.isMeasuring()", timeout=180000)
    after = row_of(page, DATA)
    check("x Measure sizes fills the size", DASH in before and DASH not in after, f"{before} -> {after}")
    shot(page, shots, f"{prefix}volumes-measured")
    choose(page, DATA)
    text = pane_text(page)
    check("x a volume shows what mounts it", "ralphy-check-reporter" in text and "/srv/data" in text, text[:600])
    check("x and its mount point", "_data" in text, text[:600])
    shot(page, shots, f"{prefix}volume-pane")


def scenario_network(page, check, shots, prefix):
    show(page, "networks")
    choose(page, NET)
    # A phone shows each container as a card, a desk as a row of the table.
    drawn = ".containers-member" if prefix else ".containers-object-table.carded tbody tr"
    page.locator(drawn).first.wait_for(state="visible", timeout=15000)
    rows = page.locator(drawn).all_inner_texts()
    ours = [row for row in rows if "ralphy-check-origin" in row or "ralphy-check-neighbor" in row]
    has = len(ours) == 2 and all("." in row for row in ours)
    check("y a network shows each container's address", has, str(rows))
    check("y and its aliases", "api" in str(ours) and "web" in str(ours), str(ours))
    if prefix:
        check("y each card names the four facts", all(w in row.lower() for row in ours for w in ("ip", "aliases", "published")), str(ours))
        wide = page.evaluate(
            """() => [...document.querySelectorAll('.containers-member, .containers-member *')]
                .filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== 'inline')
                .map((e) => e.className)"""
        )
        check("y no card scrolls sideways", wide == [], str(wide))
    shot(page, shots, f"{prefix}network-pane")


def scenario_phone(page, check, shots):
    for kind in ("images", "volumes", "networks"):
        show(page, kind)
        kept = page.evaluate(
            """() => {
              const list = document.querySelector('.containers-object-list');
              const row = list.querySelector('.containers-object-row');
              const seen = [...row.children].filter((c) => c.tagName !== 'TEMPLATE' && c.offsetWidth > 0);
              return [list.scrollWidth - list.clientWidth, seen.length];
            }"""
        )
        check(f"z {kind} keeps the name and one number", kept[0] <= 0 and kept[1] == 2, str(kept))
        shot(page, shots, f"phone-{kind}")


def covers(page, check, what):
    widths = page.evaluate(
        """() => {
          const pane = document.querySelector('.containers-object-detail');
          const tab = document.querySelector('.containers-tab');
          return [pane.getBoundingClientRect().width, tab.getBoundingClientRect().width,
                  pane.scrollWidth - pane.clientWidth];
        }"""
    )
    check(f"z the pane of {what} covers the list", widths[0] >= widths[1] - 2 and widths[2] <= 0, str(widths))


def run(page, check, shots, docker):
    scenario_counts(page, check, docker)
    scenario_unused(page, check, shots, "images", SPARE_IMAGE, LAYERS)
    scenario_unused(page, check, shots, "volumes", SPARE, DATA)
    scenario_image(page, check, shots, "")
    scenario_sizes(page, check, shots, "")
    scenario_network(page, check, shots, "")
    page.locator(".containers-object-detail .containers-detail-close").click()
    shot(page, shots, "networks")


def run_phone(page, check, shots):
    scenario_phone(page, check, shots)
    for what, scenario in (("an image", scenario_image), ("a volume", scenario_sizes), ("a network", scenario_network)):
        scenario(page, check, shots, "phone-")
        covers(page, check, what)
        page.locator(".containers-object-detail .containers-detail-close").click()
