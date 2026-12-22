/* ---------------------------------------------------------------------------
   The branch dialog and the checkout menu (#621): an Alpine component around
   the Switch branch modal.

   The branch chip of a project row sends `workbench:branch-open`; the
   checkout chips of the Files bar and of the Changes view send
   `workbench:checkout-menu`. The dialog switches and creates branches through
   the daemon's `branch.*` verbs, and the checkout menu picks a checkout or
   removes a worktree. A refused branch act is held in the store `checkouts`
   (`branchError`), and the files show it under the Files bar.

   The selected checkouts and the worktree listings are the Alpine store
   `checkouts` (wb-checkouts-store.ts). It reaches `shell()` only through the
   names in its `uses` (ADR-0073 D4). `main.ts` registers it (ADR-0075 D5).
   --------------------------------------------------------------------------- */
import { component, emptyRecord } from "./wb-alpine.ts";
import { commitAge, matching, openOrder } from "./wb-branch-order.ts";
import type { BranchListing } from "./wb-branch-order.ts";
import { WBFail } from "./wb-fail.ts";
import { textOr } from "./wb-fleet.ts";
import { WBProject } from "./wb-project.ts";
import { WBSessionRoute } from "./wb-session-route.ts";
import { sendWindow } from "./wb-events.ts";
import type { CheckoutRow, Project } from "./wb-shell-types.d.ts";

export function wbBranchDialog() {
  // Every `shell()` member this component's code or markup reads or calls.
  return component([], {
    // The branch chip opens a filtered picker; switching or creating goes
    // through the daemon's `branch.*` verbs. The header reflects the pick
    // optimistically.
    branchOpen: false,
    branchModal: {
      slug: null as string | null,
      filter: "",
      branches: [] as string[],
      current: "",
      primaryBranch: "",
      dirty: false,
      checkoutDirty: false,
      // Branch name -> the worktree that holds it (from `branch.list`; an
      // older peer sends none).
      worktrees: emptyRecord<string>(),
      // The default branch, the time of each last commit and the branches
      // merged into the default one (from `branch.list`; an older peer sends
      // none, and the list keeps its old order).
      defaultBranch: "",
      dates: emptyRecord<string>(),
      merged: [] as string[],
      mergedOpen: false,
    },
    // The `worktree.remove` calls in flight, per repo ref: a second delete of
    // the same worktree is ignored until its re-read lands; another worktree
    // of the same repo can be deleted at the same time.
    worktreeRemoving: emptyRecord<string[]>(),

    init() {
      window.addEventListener("workbench:branch-open", (e) => {
        this.openBranchModal(e.detail.project);
      });
      window.addEventListener("workbench:checkout-menu", (e) => {
        this.openCheckoutChip(e.detail.project, e.detail.anchor);
      });
    },

    openBranchModal(p: Project) {
      if (!this.$store.checkouts.canSwitchBranch(p)) return;
      // Reaching for the picker IS the next branch act.
      this.$store.checkouts.branchRefused("");
      const ref = this.$store.projects.repoRef(p);
      // Under a selection "current" is the WORKTREE's branch (#407).
      const ck = this.$store.checkouts.checkoutOf(ref);
      const wt =
        (ck ?? "") === ""
          ? null
          : (this.$store.checkouts.worktreeListings[ref]?.worktrees ?? []).find(
              (w) => w.name === ck,
            );
      this.branchModal = {
        slug: ref,
        filter: "",
        branches: [...p.branches],
        current: wt ? wt.branch || "HEAD" : p.branch,
        primaryBranch: p.branch,
        dirty: p.dirty,
        // The dirty warning is about the tree the switch will hit (#407);
        // `dirty` stays the primary's for its picker row.
        // The dirty-tree note shows because a run aborts on a dirty tree and a checkout can fail
        // against uncommitted files.
        checkoutDirty: wt ? wt.dirty : p.dirty,
        worktrees: {},
        defaultBranch: "",
        dates: {},
        merged: [],
        mergedOpen: false,
      };
      this.branchOpen = true;
      void this.loadBranches(ref);
      // The chip's dirty dot and the `current` seed above read the listing.
      void this.$store.checkouts.ensureWorktreeListing(ref);
      void this.$nextTick(() => {
        this.$refs["branchFilter"]?.focus();
      });
    },

    // The repo's real local branches via `branch.list` (#199). A failed read
    // empties the list (M5).
    async loadBranches(slug: string) {
      try {
        const reply = await window.WBDaemon.observe(
          "branch.list",
          window.WBDaemon.withCheckout({ repo: slug }, this.$store.checkouts.checkoutOf(slug)),
        );
        if (this.branchModal.slug !== slug) return; // modal moved on — leave it
        // oxlint-disable-next-line typescript/no-unnecessary-condition -- tests answer null
        if (reply?.status !== "ok") {
          this.branchModal.branches = [];
          this.$store.modals.flash("Could not load the branches.");
          return;
        }
        // The daemon nests the CLI's `{current, branches:[]}` JSON under the
        // `branches` field (lib.rs Query reply), same as `reply.board.*` /
        // `reply.issue.*` — read one level deeper, not the top level.
        this.takeBranchListing(reply.branches ?? {});
      } catch {
        if (this.branchModal.slug === slug) {
          this.branchModal.branches = [];
          this.$store.modals.flash("Could not load the branches.");
        }
      }
    },

    takeBranchListing(data: BranchListing) {
      const m = this.branchModal;
      if (Array.isArray(data.branches)) m.branches = data.branches;
      m.current = textOr(data.current, m.current);
      m.worktrees = data.worktrees ?? {};
      m.defaultBranch = textOr(data.default, "");
      m.dates = data.dates ?? {};
      m.merged = data.merged ?? [];
    },

    closeBranchModal() {
      this.branchOpen = false;
    },

    // The branches not merged, filtered: current, default, then newest first.
    branchList() {
      const m = this.branchModal;
      const open = m.branches.filter((b) => !m.merged.includes(b));
      const dated = Object.keys(m.dates).length > 0;
      return matching(openOrder(open, m.current, m.defaultBranch, dated), m.filter);
    },
    // The branches merged into the default one that the filter holds.
    mergedMatches() {
      const m = this.branchModal;
      return matching(
        m.branches.filter((b) => m.merged.includes(b)),
        m.filter,
      );
    },
    // The group is closed until a click opens it; a typed filter opens it.
    mergedIsOpen() {
      return this.branchModal.mergedOpen || this.branchModal.filter.trim() !== "";
    },
    mergedList() {
      return this.mergedIsOpen() ? this.mergedMatches() : [];
    },
    mergedShown() {
      return this.mergedMatches().length > 0;
    },
    mergedLabel() {
      const into = this.branchModal.defaultBranch || "the default branch";
      return `Merged into ${into} · ${this.mergedMatches().length}`;
    },
    mergedChevron() {
      return this.mergedIsOpen() ? "bi-chevron-down" : "bi-chevron-right";
    },
    toggleMerged() {
      this.branchModal.mergedOpen = !this.branchModal.mergedOpen;
    },
    noBranchMatch() {
      return (
        this.branchList().length === 0 && this.mergedList().length === 0 && !this.canCreateBranch()
      );
    },
    branchIsDefault(name: string) {
      return name === this.branchModal.defaultBranch && name !== this.branchModal.current;
    },
    branchAge(name: string) {
      return commitAge(this.branchModal.dates[name], Date.now());
    },

    openCheckoutChip(p: Project, anchor: HTMLElement) {
      const ref = this.$store.projects.repoRef(p);
      const listing = this.$store.checkouts.worktreeListings[ref] ?? null;
      const mine = this.$store.projects.liveSessions.filter((s) =>
        WBSessionRoute.matchesRepo(s, ref),
      );
      window.WBConsole.checkoutMenu({
        anchor,
        host: document.body,
        rows: window.WBConsole.checkoutMenuRows(
          listing,
          this.$store.checkouts.checkoutOf(ref),
          mine,
          { branch: p.branch, dirty: p.dirty },
        ),
        onPick: (row) => {
          this.$store.checkouts.setCheckout(ref, row.primary ? null : row.name);
        },
        onRemove: (row) => this.removeWorktree(ref, row),
      });
    },

    // The create row shows only when the typed name matches no existing branch.
    canCreateBranch() {
      const name = this.branchModal.filter.trim();
      if (!name) return false;
      return !this.branchModal.branches.some((b) => b.toLowerCase() === name.toLowerCase());
    },

    // The path of the other worktree that has `name` checked out, or "". The
    // current branch is never held: this tree has it.
    branchHeldBy(name: string) {
      if (name === this.branchModal.current) return "";
      return this.branchModal.worktrees[name] ?? "";
    },

    branchIsCurrent(name: string) {
      return name === this.branchModal.current;
    },
    branchIcon(name: string) {
      return this.branchIsCurrent(name) ? "bi-check2" : "bi-git";
    },
    branchAriaDisabled(name: string) {
      return this.branchHeldBy(name) ? "true" : null;
    },

    // Enter = act on the top match, else create the typed branch (quick-pick).
    // A held top match does nothing: it cannot be switched to.
    branchEnter() {
      const top = this.branchList()[0] ?? this.mergedList()[0];
      if (top !== undefined) {
        if (!this.branchHeldBy(top)) this.switchBranch(top);
      } else if (this.canCreateBranch()) this.createBranch();
    },

    // Under a selected worktree (#407) the act lands on THAT tree's HEAD:
    // `p.branch` is the primary's and must not move, so no optimistic update —
    // the chip converges from `_mutateBranch`'s forced `worktree.list` re-read.
    switchBranch(name: string) {
      if (this.branchHeldBy(name)) return;
      if (this.$store.connection.writeLocked()) {
        this.$store.modals.flash(this.$store.connection.writeLockReason());
        this.closeBranchModal();
        return;
      }
      if (name !== this.branchModal.current) {
        const slug = this.branchModal.slug;
        const checkout = this.$store.checkouts.checkoutOf(slug);
        const p =
          (checkout ?? "") === ""
            ? this.$store.projects.projects.find((x) => this.$store.projects.repoRef(x) === slug)
            : null;
        const prev = p?.branch;
        // optimistic — the chip updates immediately
        if (p) this.$store.projects.setRowGit(p, { branch: name });
        window.WB.emit("branch-switch", { project: slug, branch: name, checkout });
        // The run-lock-aware `branch.switch` Mutate (#199): refusal → revert.
        void this._mutateBranch("branch.switch", slug, name, () => {
          if (p) this.$store.projects.setRowGit(p, { branch: prev });
        });
      }
      this.closeBranchModal();
    },

    createBranch() {
      if (!this.canCreateBranch()) return;
      if (this.$store.connection.writeLocked()) {
        this.$store.modals.flash(this.$store.connection.writeLockReason());
        return;
      }
      const name = this.branchModal.filter.trim();
      const from = this.branchModal.current;
      const slug = this.branchModal.slug;
      const checkout = this.$store.checkouts.checkoutOf(slug);
      const p =
        (checkout ?? "") === ""
          ? this.$store.projects.projects.find((x) => this.$store.projects.repoRef(x) === slug)
          : null;
      const prevBranch = p?.branch;
      const prevBranches = p ? [...p.branches] : undefined;
      // A fresh branch is checked out onto.
      if (p) {
        this.$store.projects.setRowGit(p, {
          branches: [...p.branches, name],
          branch: name,
        });
      }
      window.WB.emit("branch-create", { project: slug, name, from, checkout });
      void this._mutateBranch("branch.create", slug, name, () => {
        if (p) this.$store.projects.setRowGit(p, { branch: prevBranch, branches: prevBranches });
      });
      this.closeBranchModal();
    },

    // The chip menu's trash action: `worktree.remove` (#409). The row leaves
    // the listing at once; the re-read after the reply is the truth, so the
    // selection resets from it (`checkoutAfterListing`), never from the
    // reply's status. Only a refusal that kept the worktree opens a notice
    // with one OK: the menu it came from has closed. A worktree that is gone
    // with its branch kept is a flash. A cancel makes NO daemon call.
    async removeWorktree(slug: string, w: CheckoutRow) {
      if (!slug || w.primary || this._removing(slug, w.name)) return;
      const ok = await this.$store.modals.askConfirm({
        title: `Delete worktree ${w.name}?`,
        message:
          "The worktree folder is deleted from the disk. " +
          "Its branch is deleted too, unless it has commits that are not on the base branch.",
        confirmLabel: "Delete",
        danger: true,
      });
      if (!ok || this._removing(slug, w.name)) return;
      this._setRemoving(slug, w.name, true);
      // Cleared on every path, last: no entry means the re-read landed too, and
      // a delete that threw can be tried again.
      try {
        const failure = await this._sendRemove(slug, w.name);
        await this.$store.checkouts.ensureWorktreeListing(slug, true);
        this._reportRemoval(slug, w.name, failure);
      } finally {
        this._setRemoving(slug, w.name, false);
      }
    },
    // Send `worktree.remove` with the row hidden, and return the failure to
    // report, or `null`. The row is shown again on every path, so a throw
    // here never leaves it hidden from the next listing.
    async _sendRemove(slug: string, name: string): Promise<string | null> {
      try {
        this.$store.checkouts.hideWorktree(slug, name);
        try {
          const reply = await window.WBDaemon.observe("worktree.remove", { repo: slug, name });
          return WBFail.isError(reply)
            ? WBFail.cause(reply, "The daemon refused to delete the worktree.")
            : null;
        } catch {
          return "Could not reach the daemon. Check whether the worktree was deleted.";
        }
      } finally {
        this.$store.checkouts.unhideWorktree(slug, name);
      }
    },
    _removing(slug: string, name: string) {
      return (this.worktreeRemoving[slug] ?? []).includes(name);
    },
    _setRemoving(slug: string, name: string, on: boolean) {
      // A repo with no delete in flight has no entry: the browser checks wait
      // for an empty object.
      const { [slug]: old = [], ...others } = this.worktreeRemoving;
      const rest = old.filter((n) => n !== name);
      const names = on ? [...rest, name] : rest;
      this.worktreeRemoving = names.length > 0 ? { ...others, [slug]: names } : others;
    },
    // After the re-read: a worktree still listed was refused; a listing that
    // could not be read says nothing, so the reply decides.
    _reportRemoval(slug: string, name: string, failure: string | null) {
      const listing = this.$store.checkouts.worktreeListings[slug];
      const ck = this.$store.checkouts.checkoutOf(slug);
      if (ck !== null && WBProject.checkoutAfterListing(ck, listing) === null) {
        this.$store.checkouts.checkoutGone(slug, ck);
      }
      const kept = !listing || listing.worktrees.some((x) => x.name === name);
      const reason = failure === "" ? null : failure;
      if (reason !== null && kept) {
        void window.WBConsole.askNotice({
          title: `Could not delete worktree ${name}`,
          message: reason,
        });
      } else this.$store.modals.flash(reason ?? `Worktree ${name} deleted`);
    },

    // Await a `branch.*` Mutate; on a `{status:"error"}` refusal (a held
    // run.lock, ADR-0036 §6) run `revert` and report the verbatim message under
    // the chip AND in the runs flash (the aside is closed by default). Carries
    // the selected checkout (#407): the worktree's HEAD moves, never the
    // primary's.
    async _mutateBranch(verb: string, slug: string | null, name: string, revert: () => void) {
      try {
        const reply = await window.WBDaemon.observe(
          verb,
          WBDaemon.withCheckout({ repo: slug, name }, this.$store.checkouts.checkoutOf(slug)),
        );
        if (WBFail.isError(reply)) {
          revert();
          this._branchRefused(
            WBFail.failed(
              reply,
              verb === "branch.create"
                ? "Could not create the branch: the daemon gave no reason."
                : "Could not switch branch: the daemon gave no reason.",
            ),
          );
        }
      } catch {
        // A transport throw is NOT a refusal, so the optimistic update STAYS —
        // the verb may have landed.
        this._branchRefused("Could not reach the daemon. Check whether the branch changed.");
      } finally {
        // Re-read the listing on every path (an unconfirmed switch may have
        // landed); a moved HEAD also changes the working tree and sync row.
        void this.$store.checkouts.ensureWorktreeListing(slug, true);
        if (slug !== null && slug !== "") {
          sendWindow(window, "workbench:changes-read", { ref: slug });
        }
      }
    },
    // The Projects panel's counterpart to `_changesRefused` (wb-changes-panel.ts).
    _branchRefused(msg: string) {
      this.$store.checkouts.branchRefused(msg);
      this.$store.modals.flash(msg);
    },
  });
}
