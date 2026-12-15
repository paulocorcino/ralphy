/* ---------------------------------------------------------------------------
   The modal stack of this page: the Alpine store `modals` (#621; ADR-0073 D6
   and the amendment of 2026-10-08, decisions 3 and 6).

   The store is the one owner of the open modals and their order, the confirm
   and prompt dialogs, and the flash line. Its fields change only through its
   own methods. `shell()` code reads `this.$store.modals`, the markup reads
   `$store.modals`, a component reads it through the `$store` magic, and code
   outside Alpine reads `Alpine.store("modals")`.

   Every `.modal-scrim` in index.html takes its behavior from `scrim()`. The
   open flag it names is read on the scope of the scrim, the `this` Alpine
   gives each function of the binding, so a component keeps its own flag.

   It reads no `shell()` member and calls no component; it reads the store
   `connection`. It calls the door for operator messages (wb-messages.ts)
   only for the toast, which the door builds in the DOM: the door's `flash`
   and `askInShell` end here, so a call back for them would loop.

   `main.ts` registers it as `modals`, first of the stores. `modalsStore`
   builds it without Alpine, so `node --test` can test it (ADR-0073 D3, D6).
   --------------------------------------------------------------------------- */
import { WBReleaseDialogs } from "./wb-release-dialogs.ts";
import { WBSecurityDialog } from "./wb-security-dialog.ts";
import { WBSettingsDialog } from "./wb-settings-dialog.ts";
import type { Messages } from "./wb-messages.ts";
import type { ConfirmAsk, ModalEntry, PromptAsk, Timer } from "./wb-shell-types.d.ts";
import { canFocus, isElement, isTextField } from "./wb-dom-need.ts";
import { isRecord } from "./wb-api.ts";

/** What `main.ts` gives the store. */
export type ModalsStoreDeps = {
  /** The door for operator messages. */
  messages: Messages;
};

// Whether the focus is on an element that takes the keys: a field, an editable
// element or the code editor.
function focusTakesKeys(el: Element | null) {
  return Boolean(
    el &&
    (el.tagName === "INPUT" ||
      el.tagName === "TEXTAREA" ||
      ("isContentEditable" in el && el.isContentEditable === true) ||
      el.closest(".monaco-editor")),
  );
}

// The confirm dialog's state for `opts`, open.
function confirmModalOf(opts: ConfirmAsk) {
  return {
    open: true,
    title: (opts.title ?? "") || "Confirm",
    message: opts.message ?? "",
    confirmLabel: (opts.confirmLabel ?? "") || "Confirm",
    cancelLabel: (opts.cancelLabel ?? "") || "Cancel",
    danger: opts.danger ?? false,
  };
}

// Whether the Settings, Security, Run or Branch dialog is on the modal stack.
function blockingDialogOpen(modals: { modalOpen(path: string): boolean }) {
  return (
    modals.modalOpen(WBSettingsDialog.openFlag) ||
    modals.modalOpen(WBSecurityDialog.openFlag) ||
    modals.modalOpen("runOpen") ||
    modals.modalOpen("branchOpen")
  );
}

// The dialog of a scrim, and the controls in it a key can reach: visible and
// enabled, in document order.
function dialogControls(scrimEl: Element) {
  const dialog = scrimEl.querySelector('[role="dialog"], [role="alertdialog"]') ?? scrimEl;
  const controls = Array.from(
    dialog.querySelectorAll<HTMLElement & { disabled?: boolean }>(
      'button, input, select, textarea, [href], [tabindex]:not([tabindex="-1"])',
    ),
  ).filter((el) => el.disabled !== true && el.getClientRects().length > 0);
  return { dialog, controls };
}

// Tab and Shift+Tab go round the controls of the open modal and never leave
// it for the page behind the scrim.
function keepTabInside(e: KeyboardEvent, scrimEl: Element) {
  const { dialog, controls } = dialogControls(scrimEl);
  const first = controls[0];
  const last = controls.at(-1);
  if (!first || !last) {
    e.preventDefault();
    return;
  }
  const active = document.activeElement;
  const outside = !dialog.contains(active);
  if (e.shiftKey && (outside || active === first)) {
    e.preventDefault();
    last.focus();
  } else if (!e.shiftKey && (outside || active === last)) {
    e.preventDefault();
    first.focus();
  }
}

// Why `name` cannot be a `/`-separated path below the folder, or "" when it can.
function nameProblem(name: string) {
  if (!name) return "name is required";
  if (name.includes("\\")) return "use / to separate folders";
  if (name.includes(":")) return "a name cannot contain :";
  const bad = name.split("/").some((part) => part === "" || part === "." || part === "..");
  return bad ? "a folder name cannot be empty, . or .." : "";
}

// `deps` is the shape every store takes; the store is where the door's flash
// and confirm end, so it calls the door only for the toast.
export function modalsStore(deps: ModalsStoreDeps) {
  // The pending dialogs' resolvers: closure `let`s, out of Alpine's data.
  let confirmResolve: ((ok: boolean) => void) | null = null;
  let promptResolve: ((name: string | null) => void) | null = null;
  return {
    // The flash line; `flash` writes it, and it clears itself.
    runsActionMsg: "",
    _actionTimer: null as Timer,
    // The message door (`wb-messages.ts`), `shell()` and the components flash here.
    flash(msg: string) {
      this.runsActionMsg = msg;
      clearTimeout(this._actionTimer);
      this._actionTimer = setTimeout(() => (this.runsActionMsg = ""), 2600);
    },
    // A component's toast: the door's, at the bottom of the page.
    toast(text: string) {
      deps.messages.toast({ text });
    },

    // --- modal stack ------------------------------------------------------
    // The open modals, oldest first: `{ path, opener }`. Only the last one
    // answers Escape, and each returns focus to its opener on close.
    _modalStack: [] as ModalEntry[],
    // The confirm dialog (replaces window.confirm); `askConfirm` opens it.
    confirmModal: {
      open: false,
      title: "",
      message: "",
      confirmLabel: "Confirm",
      cancelLabel: "Cancel",
      danger: false,
    },
    // The prompt dialog (replaces window.prompt, which is suppressible
    // per-origin and never appears in an unfocused popup). `askPrompt`
    // resolves the typed string, or null.
    promptModal: {
      open: false,
      title: "",
      message: "",
      value: "",
      placeholder: "",
      confirmLabel: "Create",
      error: "",
    },
    // The Escape keydown a modal has already answered.
    _escapeEvent: null as Event | null,
    // The one binding every `.modal-scrim` in index.html uses:
    // `x-bind="$store.modals.scrim('runOpen', () => closeRunModal())"`. `path`
    // names the open flag on the scrim's scope, dotted for a nested one
    // (`$store.modals.confirmModal.open`). Alpine evaluates the object once per
    // scrim, so `was` lives as long as the element, and runs each function
    // with the scrim's scope as `this`.
    // A click on the scrim closes nothing: a stray click must not throw away
    // what a modal holds. Only its own buttons and Escape close it.
    scrim(path: string, close: () => void) {
      const isOpen = (scope: object) =>
        path.split(".").reduce<unknown>((o, k) => (isRecord(o) ? o[k] : undefined), scope);
      let was = false;
      // oxlint-disable-next-line unicorn/no-this-assignment -- Alpine binds `this` to its scope
      const self = this;
      return {
        "x-show"(this: object) {
          return isOpen(this);
        },
        // Every open scrim hears the same window keydown; only the top one acts,
        // so a confirm raised over another modal closes alone. The event is
        // marked because the browser runs Alpine's effects between two
        // listeners: the close pops the stack before the next scrim is asked,
        // and the modal under it would read as the top.
        "@keydown.escape.window"(this: object, e: Event) {
          if (self._escapeEvent === e) return;
          if (Boolean(isOpen(this)) && self.isTopModal(path)) {
            self._escapeEvent = e;
            close();
          }
        },
        // Only the top modal keeps the focus, as only it answers Escape.
        "@keydown.tab.window"(this: { $el: Element }, e: KeyboardEvent) {
          if (Boolean(isOpen(this)) && self.isTopModal(path)) keepTabInside(e, this.$el);
        },
        // Watches the flag, not the close methods: `logOff()` clears flags
        // directly, and that close must still pop the stack.
        "x-effect"(this: { $el: Element }) {
          const open = Boolean(isOpen(this));
          if (open === was) return;
          was = open;
          if (open) self.modalOpened(path, this.$el);
          else self.modalClosed(path);
        },
      };
    },
    isTopModal(path: string) {
      return this._modalStack.at(-1)?.path === path;
    },
    // Whether the modal with this open-flag path is open, at any depth. Code
    // outside a dialog's component asks this, never the flag (ADR-0073 D5).
    modalOpen(path: string) {
      return this._modalStack.some((m) => m.path === path);
    },
    modalOpened(path: string, scrimEl: Element) {
      const active = document.activeElement;
      this._modalStack.push({ path, opener: canFocus(active) ? active : null });
      // One frame later: `x-show` has flipped by then, and a modal that focuses
      // its own field on open (Branch, Prompt) has already done so.
      window.requestAnimationFrame(() => {
        const { dialog, controls } = dialogControls(scrimEl);
        if (dialog.contains(document.activeElement)) return;
        // The header ✕ is the last resort: it leads every modal, and the
        // operator came for the content.
        (controls.find((el) => !el.classList.contains("modal-x")) ?? controls[0])?.focus();
      });
    },
    modalClosed(path: string) {
      const i = this._modalStack.findLastIndex((m) => m.path === path);
      if (i < 0) return;
      const opener = this._modalStack.splice(i, 1)[0]?.opener;
      if (opener?.isConnected === true) opener.focus();
    },
    // Accelerators are ignored while typing or while a modal is up.
    // `allowTerminal`: a key that must also work from inside a terminal (the
    // column walk); xterm's input is a TEXTAREA.
    consoleShortcutsBlocked(allowTerminal = false) {
      if (!window.Alpine.store("connection").authed) return true;
      if (blockingDialogOpen(this)) return true;
      if (this.modalOpen(WBReleaseDialogs.whatsNewFlag)) return true;
      const el = document.activeElement;
      // oxlint-disable-next-line typescript/no-unnecessary-condition -- a test's element has none
      if (allowTerminal && el?.closest?.(".xterm")) return false;
      return focusTakesKeys(el);
    },
    // Resolve `true`/`false` on the operator's choice. A pending dialog is
    // settled `false` first so a second call never strands its promise.
    askConfirm(opts: ConfirmAsk = {}) {
      if (confirmResolve) this.confirmRespond(false);
      this.confirmModal = confirmModalOf(opts);
      return new Promise<boolean>((resolve) => {
        confirmResolve = resolve;
      });
    },
    // Close the dialog and settle its promise with the choice.
    // Enter confirms unless a button has focus, and is default-prevented: closing hands focus back
    // to the opener, and its keypress would click that button again.
    confirmRespond(ok: boolean) {
      this.confirmModal.open = false;
      const resolve = confirmResolve;
      confirmResolve = null;
      if (resolve) resolve(ok);
    },
    confirmEnter(event: KeyboardEvent) {
      const onButton = isElement(event.target) && event.target.closest("button") !== null;
      if (!this.confirmModal.open || onButton) return;
      event.preventDefault();
      this.confirmRespond(true);
    },
    confirmButtonClass() {
      return this.confirmModal.danger ? "danger" : "accent";
    },
    // Resolve the typed string, or `null`. Mirrors askConfirm.
    askPrompt(opts: PromptAsk = {}) {
      if (promptResolve) this.promptRespond(null);
      this.promptModal = {
        open: true,
        title: (opts.title ?? "") || "Name",
        message: opts.message ?? "",
        value: opts.value ?? "",
        placeholder: opts.placeholder ?? "",
        confirmLabel: (opts.confirmLabel ?? "") || "Create",
        error: "",
      };
      // Focus after Alpine has painted; caret at the end, not selected.
      queueMicrotask(() => {
        const el = document.querySelector("#prompt-input");
        if (!isTextField(el)) return;
        el.focus();
        el.setSelectionRange(el.value.length, el.value.length);
      });
      return new Promise<string | null>((resolve) => {
        promptResolve = resolve;
      });
    },
    // The prompt's field changed: keep the text, and clear the refusal under
    // it. The markup calls this, so the store stays the one writer of its
    // fields.
    promptTyped(value: string) {
      this.promptModal.value = value;
      this.promptModal.error = "";
    },
    // A path the daemon would refuse is refused HERE, dialog open. The daemon
    // confines every level regardless (`fswrite::create`); this says what is
    // wrong with the text.
    promptSubmit() {
      const name = this.promptModal.value.trim();
      const bad = nameProblem(name);
      if (bad) {
        this.promptModal.error = bad;
        return;
      }
      this.promptRespond(name);
    },
    // Close the dialog and settle its promise with `name` (null = cancelled).
    promptRespond(name: string | null) {
      this.promptModal.open = false;
      const resolve = promptResolve;
      promptResolve = null;
      if (resolve) resolve(name);
    },
  };
}

/** The Alpine store `modals`. */
export type ModalsStore = ReturnType<typeof modalsStore>;
