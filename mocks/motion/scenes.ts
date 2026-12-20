import { advance, attention, changeLabel } from "./fixture.ts";
import { phone } from "./desk.ts";
import { all, effects, factor, one, setMode } from "./effects.ts";
import { project } from "./sample.ts";

declare const Alpine: {
  store(name: "tabs"): {
    openTab(tab: { path: string; title: string; project: string; ftype: string }): void;
  };
  store(name: "modals"): { toast(text: string): void };
};

type Cue = [description: string, duration: number, action: () => void];
type Chapter = { name: string; cues: Cue[] };
const side = '.rail [title="Projects"]';
const kanban = '.rail [title^="Kanban"]';
const runButton = '.rail [title="Runs"]';
const click = (selector: string) => one(selector)?.click();
const tap = (selector: string) => () => click(selector);
const first = () => all(".session-window")[0];
const last = () => all(".session-window").at(-1);
const menu = ".consoles-plus";

function show(selector: string, open = true) {
  if (one(selector)?.matches(".active") !== open) click(selector);
}

function openAtlas() {
  const atlas = one(".project-head");
  if (atlas && !atlas.closest(".open")) atlas.click();
  return !!atlas;
}

function projects() {
  show(side);
  openAtlas();
}

function hideSide() {
  click(".rail > button.active:is([title=Projects],[title=Changes])");
}

function file(path: string) {
  if (phone.matches) hideSide();
  const title = path.split("/").at(-1) ?? path;
  Alpine.store("tabs").openTab({ path, title, project, ftype: "markdown" });
}

function focusFirst() {
  first()?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0 }));
}

function maximize() {
  first()?.querySelector<HTMLElement>(".session-max")?.click();
}

function folder() {
  const docs = all(".wb-title").find((el) => el.textContent === "docs");
  const row = docs?.closest(".wb-row");
  if (!row?.matches(".wb-expanded")) row?.querySelector<HTMLElement>(".wb-expander")?.click();
}

function assignIssue() {
  changeLabel(true);
  requestAnimationFrame(() => {
    const col = one(".kanban-col.col-agent");
    if (col && col.getBoundingClientRect().right > innerWidth) {
      col.scrollIntoView({
        block: "nearest",
        inline: "start",
        behavior: factor() ? "smooth" : "instant",
      });
    }
  });
}

function settings(page: string) {
  all(".settings-navitem")
    .find((el) => el.textContent?.trim() === page)
    ?.click();
}

function card(id: string) {
  return all(".kanban-card").find((el) => el.querySelector(".kc-num")?.textContent === id);
}

const chapters: Chapter[] = [
  {
    name: "Consoles",
    cues: [
      ["Focus changes the title and border. The text stays still.", 160, focusFirst],
      ["Maximize once and reveal the extra space.", 220, maximize],
      ["A fading outline leads back to the previous size.", 220, maximize],
      [
        "Open a menu next to its button.",
        160,
        () => {
          projects();
          click(menu);
        },
      ],
      [
        "A new console fades in where it will stay.",
        160,
        () => {
          click(".consoles-add .is-console");
          if (phone.matches) hideSide();
        },
      ],
      [
        "Keep the decision close to the center.",
        220,
        () => {
          if (all(".session-window").length > 2)
            last()?.querySelector<HTMLElement>(".session-close")?.click();
        },
      ],
      ["Return focus to the desk.", 120, tap(".confirm-modal .btn.danger")],
    ],
  },
  {
    name: "Projects",
    cues: [
      ["Give the desk more room.", 220, hideSide],
      ["Bring Projects back from the left edge.", 220, projects],
      ["Fold the project to see the list.", 160, tap(".project.open .project-head")],
      ["Reveal the files and consoles together.", 160, projects],
    ],
  },
  {
    name: "Files and tabs",
    cues: [
      ["Open docs. Only the new rows move.", 160, folder],
      ["Open export.md in a new tab.", 220, () => file("docs/export.md")],
      ["The gold line follows the active tab.", 220, () => file("README.md")],
      [
        "Switch files without sliding the text.",
        220,
        () => {
          all(".tab")
            .find((el) => el.textContent?.includes("export.md"))
            ?.click();
        },
      ],
      ["Return to the consoles in place.", 160, tap(".tab.fixed")],
    ],
  },
  {
    name: "Changes",
    cues: [
      ["Replace Projects with Changes in the same space.", 160, tap('.rail [title="Changes"]')],
      [
        "Open the diff and keep the lines aligned.",
        220,
        () => {
          click(".chg-face");
          if (phone.matches) hideSide();
        },
      ],
      ["Move focus back to the desk.", 220, tap(".tab.fixed")],
      ["Return to the project tree.", 160, projects],
    ],
  },
  {
    name: "Runs",
    cues: [
      ["Open Runs without moving the terminals.", 220, () => show(runButton)],
      [
        "The trail connects the completed issue to the next one.",
        280,
        () => advance(73, "planning"),
      ],
      ["Reveal the new steps as a group.", 160, () => advance(73, "executing")],
      ["Close the panel with a short fade.", 120, () => show(runButton, false)],
    ],
  },
  {
    name: "Board",
    cues: [
      [
        "Show the board over the desk.",
        160,
        () => {
          show(kanban);
          one(".kanban-cols")?.scrollTo(0, 0);
          changeLabel(false);
        },
      ],
      ["Issue #80 gains a label and moves to Ready for agent.", 280, assignIssue],
      ["Open the issue from its new column.", 220, () => card("#80")?.click()],
      ["Keep the selected card in view.", 120, tap(".kd-x")],
      ["Return to the same workspace.", 120, () => show(kanban, false)],
    ],
  },
  {
    name: "Settings",
    cues: [
      ["The account menu appears beside its button.", 160, tap(".avatar-btn")],
      ["Dim the workspace and bring Settings into focus.", 220, tap('.rail [title="Settings"]')],
      ["Switch sections without moving the navigation.", 160, () => settings("Consoles")],
      ["Open the notification preferences.", 160, () => settings("Notifications")],
      [
        "Confirm the choice in place. This preview uses sample data.",
        160,
        () => {
          const check = all(".set-check").find((el) => el.offsetWidth);
          check?.click();
        },
      ],
      ["Dismiss the dialog faster than it opened.", 120, tap(".settings-modal .modal-x")],
    ],
  },
  {
    name: "Attention",
    cues: [
      ["The bell shows a new request once, without pulsing.", 160, () => attention(true)],
      ["Read the result beside the bell.", 160, tap(".rail-attention > button")],
      ["Focus the console that finished the checks.", 160, tap(".attention-main")],
      [
        "Show a brief confirmation below the work area.",
        160,
        () => {
          Alpine.store("modals").toast("All 4 export tests passed.");
        },
      ],
      ["Let the message fade out.", 120, tap(".wb-toast-close")],
    ],
  },
];

let chapter = 0;
let cue = -1;
let timer: number | undefined;
let playing = false;
let tour = true;
let manual = false;
let ended = false;

function report() {
  const group = chapters[chapter];
  const current = group.cues[cue];
  const text = manual
    ? "Explore the sample project. Play restarts this scene."
    : (current?.[0] ?? (playing ? group.name : "Explore the desk or play the guided preview."));
  parent.postMessage(
    {
      name: "motion",
      chapter,
      cue,
      text,
      playing,
      ended,
      manual,
      titles: chapters.map((item) => item.name),
      count: group.cues.length,
      ms: current ? current[1] * factor() : 0,
    },
    "*",
  );
}

function prepare() {
  click(".wb-toast-close");
  attention(false);
  click(".settings-modal .modal-x");
  click(".kd-x");
  show(kanban, false);
  show(runButton, false);
  click(".tab.fixed");
  openAtlas();
  if (one(".session-window.maximized")) maximize();
  click(".confirm-modal .btn:not(.danger)");
  if (all(".session-window").length > 2) {
    last()?.querySelector<HTMLElement>(".session-close")?.click();
    click(".confirm-modal .btn.danger");
  }
  const name = chapters[chapter].name;
  if (name === "Runs" || name === "Consoles") advance(72, "executing");
  if (name === "Attention") focusFirst();
  if (name === "Files and tabs") click(".wb-row.wb-expanded .wb-expander");
  if (phone.matches && name !== "Projects" && name !== "Files and tabs") hideSide();
  else projects();
}

function schedule(ms: number) {
  clearTimeout(timer);
  timer = window.setTimeout(step, ms);
}

function step() {
  if (!playing) return;
  const items = chapters[chapter].cues;
  if (cue + 1 === items.length) {
    if (tour && chapter < chapters.length - 1) return start(chapter + 1, true);
    playing = false;
    ended = true;
  } else {
    cue++;
    const [, duration, action] = items[cue];
    action();
    schedule(1400 + duration * Math.max(factor(), 1));
  }
  report();
}

function start(index: number, whole: boolean) {
  clearTimeout(timer);
  chapter = index;
  cue = -1;
  playing = true;
  ended = false;
  manual = false;
  tour = whole;
  prepare();
  report();
  schedule(350 * Math.max(factor(), 1));
}

function pause() {
  clearTimeout(timer);
  playing = false;
  report();
}

function toggle() {
  if (playing) return pause();
  if (ended && tour) return start(0, true);
  if (ended || manual || cue < 0) return start(chapter, tour);
  playing = true;
  step();
}

window.addEventListener("message", (event) => {
  if (event.source !== parent || event.data?.name !== "preview") return;
  const { action, index, mode } = event.data;
  if (action === "mode") {
    setMode(mode);
    report();
  }
  if (action === "toggle") toggle();
  if (action === "tour") start(0, true);
  if (action === "scene" && chapters[index]) start(index, false);
});

window.addEventListener("load", () => {
  setMode(matchMedia("(prefers-reduced-motion: reduce)").matches ? "off" : "normal");
  if (!openAtlas()) {
    const loaded = new MutationObserver(() => {
      if (openAtlas()) loaded.disconnect();
    });
    loaded.observe(document.body, { subtree: true, childList: true });
  }
  effects();
  report();
  for (const type of ["pointerdown", "keydown", "wheel"]) {
    document.addEventListener(
      type,
      (event) => {
        if (!event.isTrusted || manual) return;
        manual = true;
        tour = false;
        ended = false;
        pause();
      },
      true,
    );
  }
  document.addEventListener("visibilitychange", () => {
    if (document.hidden && playing) pause();
  });
});
