// The desk as this page knows it (ADR-0050 amendment 2026-10-04, changes, not
// the desk): the daemon's last desk, the desk changes this page made that the
// daemon has not answered yet, and the view that draws the two together.
//
// PURE: data in, data out. No DOM, no fetch, no timers. `wb-console.ts` emits
// a change for each act, sends `nextBatch()` through the desk sink, and hands
// every desk the daemon serves to `take`.
//
// `applyChange` is the daemon's `desk::apply` rule, in JavaScript. One table
// of cases, `ui-tests/fixtures/api-desk--apply-cases.json`, runs on both
// sides, so the two cannot drift apart.
import type {
  Desk,
  DeskChange,
  DeskRecord,
  DeskFence,
  DeskNote,
  DeskRecordType,
  DeskWindowFields,
  DeskFenceFields,
  DeskNoteFields,
  Rect,
} from "./wb-types.d.ts";

// The desk this page draws: the served desk's four collections, each present.
type DeskView = Required<Pick<Desk, "windows" | "fences" | "notes" | "checkouts">>;
// Any one record, as `setFields` and `put` read it: the fields of all three
// record types, each optional.
type LooseRecord = Partial<DeskRecord & DeskFence & DeskNote>;
// The fields of any one `set`.
type LooseFields = DeskWindowFields & DeskFenceFields & DeskNoteFields;
// One value of a record field.
type FieldValue = LooseRecord[keyof LooseRecord];
// A served desk: the reply to a GET or a PUT.
type ServedDesk = Partial<Desk> | null | undefined;
// A record of any of the three types, as one collection holds it.
type AnyRecord = DeskRecord | DeskFence | DeskNote;
// The changes of one op.
type CheckoutChange = Extract<DeskChange, { op: "checkout" | "checkout-clear" }>;
type CreateChange = Extract<DeskChange, { op: "create" }>;
type SetChange = Extract<DeskChange, { op: "set" }>;

// Absent, `null` and `false` are one value on the daemon (an `Option` or a
// `bool` that is not serialised), so they are one value here.
const none = (v: FieldValue) => v == null || v === false;

const copyList = <T>(v: T[] | undefined) => (Array.isArray(v) ? v.slice() : []);

export const WBDeskSync = (function () {
  // The record types; each lives in the collection named by its plural.
  const TYPES = new Set(["window", "fence", "note"]);

  function emptyDesk(): DeskView {
    return { windows: [], fences: [], notes: [], checkouts: {} };
  }

  // A served desk as the four collections, each a fresh array: a page never
  // mutates what the daemon sent.
  function deskOf(payload: ServedDesk): DeskView {
    const map = payload?.checkouts;
    return {
      windows: copyList(payload?.windows),
      fences: copyList(payload?.fences),
      notes: copyList(payload?.notes),
      checkouts: map && typeof map === "object" && !Array.isArray(map) ? { ...map } : {},
    };
  }

  function same(a: FieldValue, b: FieldValue) {
    if (none(a) || none(b)) return none(a) && none(b);
    if (typeof a === "object" || typeof b === "object") {
      return JSON.stringify(a) === JSON.stringify(b);
    }
    return a === b;
  }

  // Set `key` on `rec` (a copy) to `value`; whether it changed. `null` and
  // `false` delete the key, the shape the daemon serves.
  function put<K extends keyof LooseRecord>(rec: LooseRecord, key: K, value: LooseRecord[K]) {
    if (same(rec[key], value)) return false;
    if (value == null || value === false) delete rec[key];
    else rec[key] = value;
    return true;
  }

  function rectOf(r: Rect) {
    return { left: r.left, top: r.top, width: r.width, height: r.height };
  }

  // The box of a record. Written without `put`: a rect is never null.
  function setRect(rec: LooseRecord, rect: Rect) {
    const r = rectOf(rect);
    if (rec.rect && same(rectOf(rec.rect), r)) return false;
    rec.rect = r;
    return true;
  }

  // The session a window holds. A `sessionId` that is gone is kept as `null`,
  // not deleted.
  function setSession(rec: LooseRecord, s: NonNullable<DeskWindowFields["session"]>) {
    let did = false;
    if (!same(rec.sessionId, s.sessionId ?? null)) {
      rec.sessionId = s.sessionId ?? null;
      did = true;
    }
    did = put(rec, "daemonId", s.daemonId ?? null) || did;
    did = put(rec, "environment", s.environment ?? null) || did;
    return did;
  }

  // `max` is always written, like the daemon's `bool` without a skip.
  function setMaxFlag(rec: LooseRecord, max: boolean) {
    if ((rec.max === true) === max) return false;
    rec.max = max;
    return true;
  }

  // The name, the done mark and Always on of a window.
  function setLabels(rec: LooseRecord, fields: LooseFields) {
    let did = false;
    // A blank name is no name: the stored one stays.
    if (typeof fields.consoleName === "string" && fields.consoleName.trim()) {
      did = put(rec, "consoleName", fields.consoleName) || did;
    }
    if (typeof fields.doneMark === "boolean") did = put(rec, "doneMark", fields.doneMark) || did;
    if (typeof fields.alwaysOn === "boolean") did = put(rec, "alwaysOn", fields.alwaysOn) || did;
    return did;
  }

  function setWindowFields(rec: LooseRecord, fields: LooseFields) {
    let did = false;
    if (typeof fields.max === "boolean") did = setMaxFlag(rec, fields.max);
    did = setLabels(rec, fields) || did;
    if ("checkout" in fields) did = put(rec, "checkout", fields.checkout ?? null) || did;
    if (fields.session) did = setSession(rec, fields.session) || did;
    return did;
  }

  function setFenceFields(rec: LooseRecord, fields: LooseFields) {
    if (typeof fields.name !== "string" || fields.name === (rec.name ?? "")) return false;
    rec.name = fields.name;
    return true;
  }

  // The file a note shows. Its `repo` and `path` are written without `put`: a
  // note keeps an empty `path`, not an absent one.
  function setNoteFile(rec: LooseRecord, f: NonNullable<DeskNoteFields["file"]>) {
    let did = false;
    if (f.repo !== rec.repo) {
      rec.repo = f.repo;
      did = true;
    }
    if ((f.path ?? "") !== (rec.path ?? "")) {
      rec.path = f.path ?? "";
      did = true;
    }
    did = put(rec, "checkout", f.checkout ?? null) || did;
    return did;
  }

  // The fields only one record type has. The daemon refuses any other.
  function setTypeFields(type: DeskRecordType, rec: LooseRecord, fields: LooseFields) {
    if (type === "window") return setWindowFields(rec, fields);
    if (type === "fence") return setFenceFields(rec, fields);
    return fields.file != null && setNoteFile(rec, fields.file);
  }

  // The fields of one `set`: the box and the lock of any record, then the
  // fields of its type. Every setter runs, so `did` never short-circuits one.
  function setFields(type: DeskRecordType, rec: LooseRecord, fields: LooseFields) {
    let did = false;
    if (fields.rect) did = setRect(rec, fields.rect);
    if (typeof fields.locked === "boolean") did = put(rec, "locked", fields.locked) || did;
    return setTypeFields(type, rec, fields) || did;
  }

  // One change onto a desk: `{ desk, changed }`, never mutating `desk`.
  function applyChange(desk: DeskView, change: DeskChange): { desk: DeskView; changed: boolean } {
    const unchanged = { desk, changed: false };
    const op = change.op;
    if (op === "checkout" || op === "checkout-clear") return applyCheckout(desk, change);
    if (!TYPES.has(change.type)) return unchanged;
    const key: `${DeskRecordType}s` = `${change.type}s`;
    const list: AnyRecord[] = desk[key];
    const id = op === "create" ? change.record.id : change.id;
    const at = list.findIndex((r) => r.id === id);
    const next = changedList(list, at, id, change);
    if (!next) return unchanged;
    return { desk: { ...desk, [key]: next }, changed: true };
  }

  // The list after a change of the record `id` at index `at` (-1: none has
  // the id), or null when nothing changed or the op changes no record.
  function changedList(
    list: AnyRecord[],
    at: number,
    id: string | undefined,
    change: DeskChange,
  ): AnyRecord[] | null {
    if (change.op === "create") return createIn(list, at, change);
    if (change.op === "set") return setIn(list, at, change);
    if (change.op === "remove") return at < 0 ? null : list.filter((r) => r.id !== id);
    return null;
  }

  // A checkout selects a tree for one project; a checkout-clear clears the
  // name it saw go.
  function applyCheckout(desk: DeskView, change: CheckoutChange) {
    const held = desk.checkouts[change.repo];
    if (change.op === "checkout" ? held === change.name : held !== change.ifName) {
      return { desk, changed: false };
    }
    const checkouts = { ...desk.checkouts };
    if (change.op === "checkout") checkouts[change.repo] = change.name;
    else delete checkouts[change.repo];
    return { desk: { ...desk, checkouts }, changed: true };
  }

  // The list after a create of the record at index `at` (-1: none has its
  // id), or null when nothing changed.
  function createIn(list: AnyRecord[], at: number, change: CreateChange): AnyRecord[] | null {
    if (at < 0) return list.concat([{ ...change.record }]);
    // A page that adopted a running console: only its session is news.
    if (change.type !== "window") return null;
    const base = list[at];
    if (!base) return null;
    const rec = { ...base };
    const r = change.record;
    const did = setFields("window", rec, {
      session: { sessionId: r.sessionId, daemonId: r.daemonId, environment: r.environment },
    });
    if (!did) return null;
    const next = list.slice();
    next[at] = rec;
    return next;
  }

  // The list after a set of the record at index `at`, or null when nothing
  // changed.
  function setIn(list: AnyRecord[], at: number, change: SetChange): AnyRecord[] | null {
    // Deleted elsewhere: a change must not bring it back.
    const base = list[at];
    if (!base) return null;
    const rec = { ...base };
    if (!setFields(change.type, rec, change.fields)) return null;
    const next = list.slice();
    next[at] = rec;
    return next;
  }

  // The daemon's desk with this page's pending changes on top.
  function overlay(server: DeskView, pending: readonly DeskChange[]) {
    return pending.reduce((d: DeskView, c) => applyChange(d, c).desk, server);
  }

  // The state of one page's desk. `phase` is one of
  //   "loading"  — no desk read yet; changes queue, nothing is sent;
  //   "ready"    — a desk was read; changes are sent;
  //   "failed"   — the daemon cannot read its desk; changes queue;
  //   "restored" — a restore happened since this page read the desk; the page
  //                reloads and sends nothing more.
  function createSync() {
    let phase: "loading" | "ready" | "failed" | "restored" = "loading";
    let rev: number | null = null;
    let generation: number | null = null;
    let seq = 0;
    let server: DeskView = emptyDesk();
    // Unanswered changes, in order. The first `inflight.count` are the batch
    // the daemon has not answered yet; a resend reuses its `seq`.
    const pending: DeskChange[] = [];
    let inflight: { seq: number; count: number } | null = null;

    return {
      phase: () => phase,
      generation: () => generation,
      rev: () => rev,
      view: () => overlay(server, pending),
      hasPending: () => pending.length > 0,
      // Take a desk the daemon served: a GET, or the reply to a PUT.
      // Returns "taken", "stale" (an older `rev` than one already taken),
      // "reload" (a restore happened since this page read the desk) or
      // "ignored" (the page is reloading).
      take(payload: ServedDesk) {
        if (phase === "restored") return "ignored";
        const gen = Number(payload?.generation) || 0;
        if (generation != null && gen > generation) {
          phase = "restored";
          return "reload";
        }
        const r = Number(payload?.rev) || 0;
        if (rev != null && r < rev) return "stale";
        rev = r;
        generation = gen;
        server = deskOf(payload);
        phase = "ready";
        return "taken";
      },
      fail() {
        if (phase !== "restored") phase = "failed";
      },
      restored() {
        phase = "restored";
      },
      emit(change: DeskChange) {
        pending.push(change);
      },
      // The body to send now: the batch in flight again (same `seq`), else
      // every pending change as a new batch. Null with nothing to send.
      nextBatch() {
        if (!inflight) {
          if (pending.length === 0) return null;
          inflight = { seq: ++seq, count: pending.length };
        }
        return {
          seq: inflight.seq,
          generation: generation ?? 0,
          changes: pending.slice(0, inflight.count),
        };
      },
      // The daemon answered the batch in flight with `reply`, its desk.
      acked(reply: ServedDesk) {
        if (inflight) pending.splice(0, inflight.count);
        inflight = null;
        return reply ? this.take(reply) : "taken";
      },
      // The daemon will never accept the batch in flight (a 400 or a 422).
      dropped() {
        if (inflight) pending.splice(0, inflight.count);
        inflight = null;
      },
      // The page is closing: every pending change, as a new batch with a
      // higher `seq`, so a batch still on the wire that lands after it is
      // ignored and nothing is applied twice.
      closingBatch() {
        if (pending.length === 0) return null;
        return { seq: ++seq, generation: generation ?? 0, changes: pending.slice() };
      },
    };
  }

  return { applyChange, overlay, createSync, emptyDesk };
})();
