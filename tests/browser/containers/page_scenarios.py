"""The pull and the removals from the page, for `cycle_scenarios.py`.

A pull of a small image, then a container of an image that the check built: the image is in
use and offers no removal, the container is removed, then (on Docker) a compose project, then
the image. Before each confirmation the list of the dialog must have objects of the check
only; else the run of the engine stops there. After it the lists of the engine are compared
with those from before.
"""

import cycle_scenarios as cycle
import objects_scenarios as objects
import tabs_scenarios as tabs

LONGER = "-kept_backup"
PULLED = "registry.k8s.io/pause:3.9"
ENGINE_WORDS = {"docker": "Docker", "wslc": "WSL", "podman": "Podman"}
SUMMARY = ".containers-removal-summary:visible"
REMOVAL = "Alpine.$data(document.querySelector('.containers-removal'))"


def mine(name):
    return name.removeprefix("localhost/").startswith("ralphy-check-")


def open_list(page, kind):
    page.locator('.rail button[title="Containers"]').click()
    if kind == "containers":
        page.locator(".containers-lists .seg-btn", has_text="Containers").click()
    else:
        objects.show(page, kind)


def image_names(page):
    return page.locator(".containers-object-row .containers-object-name").all_inner_texts()


def step_pull(case):
    page = case.page
    before = case.objects.lists()["images"]
    present = case.engine.facts_of_image(PULLED) is not None
    case.check("the image is not there before", False, present)
    if present:
        return
    open_list(page, "images")
    case.check("the list does not have it", False, PULLED in image_names(page))
    page.locator(".containers-pull-image").click()
    page.locator(".containers-pull-reference").fill(PULLED)
    select = page.locator(".containers-pull-engine")
    if select.is_visible():
        word = ENGINE_WORDS[case.key]
        label = next(t for t in select.locator("option").all_inner_texts() if word in t)
        select.select_option(label=label)
    case.shot("pull")
    case.objects.borrowed = PULLED
    page.locator(".containers-pull-go").click()
    pulls = page.locator(".tab", has_text="\u00b7 pull")
    case.within(10, "a tab for the pull", 1, pulls.count)
    case.within(120, "the engine has the image", True, lambda: case.engine.facts_of_image(PULLED) is not None)
    open_list(page, "images")
    case.within(30, "the images list shows it", True, lambda: PULLED in image_names(page))
    after = case.objects.lists()["images"]
    case.check("the engine has one image more", {case.engine.facts_of_image(PULLED)["Id"]}, after - before)
    if pulls.count():
        pulls.locator(".tab-close").first.click()


def listed(case):
    """The rows of the dialog as (ticked, text), after the safety check of its items."""
    page = case.page
    page.locator(".containers-removal-row").first.wait_for(state="visible", timeout=30000)
    items = page.evaluate(f"() => JSON.parse(JSON.stringify({REMOVAL}.items))")
    for item in items:
        names = item.get("tags") or [item["name"]]
        if not all(mine(n) or (item["kind"], n) == ("volume", case.objects.anonymous) for n in names):
            raise RuntimeError(f"the dialog lists a {item['kind']} that is not of this check")
    rows = page.locator(".containers-removal-row").all()
    case.check("one row for each object of the plan", len(items), len(rows))
    return {(row.locator("input").is_checked(), row.locator(".containers-removal-name").inner_text()) for row in rows}


def confirm(case):
    case.page.locator(".containers-removal-confirm").click()
    case.within(60, "the dialog closes", False, case.page.locator(".containers-removal-modal").is_visible)


def compare(case, before, gone):
    """What left each list of the engine since `before`. Nothing else did."""
    after = case.objects.lists()
    for kind, names in before.items():
        case.check(f"the {kind} that left the engine", gone.get(kind, set()), names - after[kind])


def choose_image(case, name):
    open_list(case.page, "images")
    case.within(case.want["seconds"], "the image is listed", True, lambda: name in image_names(case.page))
    objects.choose(case.page, name)
    return case.page.locator(".containers-remove-object")


def volume_label(name):
    return f"Volume {name[:4]}\u2026{name[-6:]}" if len(name) == 64 else f"Volume {name}"


def step_remove(case):
    page, name, kept = case.page, case.named("-page"), case.named("-kept")
    image = case.objects.build()
    net = case.named("-net")
    # The name of the first one is the start of the second one: only the first one may go.
    case.objects.volume(kept)
    case.objects.volume(case.named(LONGER))
    case.objects.create(
        name, ["-v", "/kept", "-v", f"{kept}:/data", "--network", net],
        ["sleep", "600"], ("run", "-d"), image,
    )
    made = case.engine.facts_of_container(name)
    anon = next(m["Name"] for m in made["Mounts"] if m["Destination"] == "/kept")
    case.objects.anonymous = anon
    tag = case.engine.facts_of_image(image)["RepoTags"][0]

    button = choose_image(case, tag)
    case.within(case.want["seconds"], "an image in use offers no Remove", True, button.is_disabled)
    case.check("and names its container", f"Used by {name}", button.get_attribute("title"))
    case.shot("image-in-use")

    open_list(page, "containers")
    case.within(case.want["seconds"], "its row comes by itself", 1, lambda: cycle.row(page, name).count())
    before = case.objects.lists()
    tabs.pick(page, name)
    page.locator(".containers-remove").click()
    wanted = {
        (True, f"Container {name}"), (True, volume_label(anon)), (False, volume_label(kept)),
        (False, f"Network {net}"), (False, f"Image {tag}"),
    }
    case.check("the list before the confirmation", wanted, listed(case))
    data = page.locator(".containers-removal-data .containers-removal-name").all_inner_texts()
    case.check("the named volume is in the danger box", [volume_label(kept)], data)
    row = page.locator(".containers-removal-data .containers-removal-row")
    case.check("the named volume has no reason to stay", "", row.locator(".containers-removal-note").inner_text())
    case.check("and is offered", False, row.locator("input").is_disabled())
    # On WSL containers it is not ticked, so it stays.
    more = {kept} if case.key != "wslc" else set()
    if more:
        row.locator("input").check()
    said = page.locator(SUMMARY).inner_text()
    last = "".join(f", 1 named volume ({one})" for one in more)
    case.check("the last line", f"Will be removed: container {name}, 1 anonymous volume{last}.", said)
    compare(case, before, {})
    case.shot("remove-container")
    case.removed.append(("engine.containers.remove", name))
    confirm(case)
    # The dialog closes before the stop, which takes its whole 10 s here.
    case.within(60, "the row goes", 0, lambda: cycle.row(page, name).count())
    lines = page.locator(".containers-removing")
    case.within(60, "no line of the removal stays", 0, lines.count)
    compare(case, before, {"containers": {made["Id"]}, "volumes": {anon, *more}})


def step_project(case):
    if case.key != "docker":
        return
    page, project = case.page, case.named("-project")
    net, data = f"{project}-net", f"{project}-data"
    image = case.objects.image_name
    of = f"com.docker.compose.project={project}"
    case.objects.network(net, of, "com.docker.compose.network=default")
    case.objects.volume(data, of, "com.docker.compose.volume=data")
    names = [f"{project}-api", f"{project}-db"]
    for name, service in zip(names, ("api", "db")):
        options = ["--label", of, "--label", f"com.docker.compose.service={service}", "--network", net]
        mounts = ["-v", f"{data}:/data"] if service == "db" else []
        case.objects.create(name, [*options, *mounts], ["sleep", "600"], ("run", "-d"), image)
    ids = {case.engine.facts_of_container(name)["Id"] for name in names}
    open_list(page, "containers")
    case.within(case.want["seconds"], "its rows come by themselves", 2, lambda: sum(cycle.row(page, n).count() for n in names))
    before = case.objects.lists()
    page.locator(".container-group-line", has_text=project).locator(".container-group-remove").click()
    wanted = {
        *((True, f"Container {name}") for name in names), (True, f"Network {net}"),
        (False, volume_label(data)), (False, f"Image {case.engine.facts_of_image(image)['RepoTags'][0]}"),
    }
    case.check("the list before the confirmation", wanted, listed(case))
    said = page.locator(SUMMARY).inner_text()
    case.check("the last line", "Will be removed: 2 containers, 1 network.", said)
    case.shot("remove-project")
    case.removed.append(("engine.compose.remove", project))
    confirm(case)
    case.within(case.want["seconds"], "the rows go", 0, lambda: sum(cycle.row(page, n).count() for n in names))
    compare(case, before, {"containers": ids, "networks": {net}})


def step_image(case):
    image = case.objects.image_name
    facts = case.engine.facts_of_image(image)
    tag = facts["RepoTags"][0]
    button = choose_image(case, tag)
    case.within(case.want["seconds"], "a free image offers Remove", True, button.is_enabled)
    before = case.objects.lists()
    button.click()
    case.check("the list before the confirmation", {(True, f"Image {tag}")}, listed(case))
    case.shot("remove-image")
    case.removed.append(("engine.image.remove", facts["Id"].removeprefix("sha256:")))
    confirm(case)
    case.within(case.want["seconds"], "its row goes", False, lambda: tag in image_names(case.page))
    compare(case, before, {"images": {facts["Id"]}})
    open_list(case.page, "containers")


STEPS = [
    ("10 pull", step_pull), ("10 remove", step_remove), ("10 project", step_project),
    ("10 image", step_image),
]
