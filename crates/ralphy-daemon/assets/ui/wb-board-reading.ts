/* ---------------------------------------------------------------------------
   The read of the board (`loadBoard` of wb-board.ts): the `board.list` fold of
   the open project, given to the store `board`, and the follow-up read that
   a trigger during the fold earns.

   The step takes the board component as `board`.
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";
import { boardFold, readFold } from "./wb-board-read.ts";
import { WBFail } from "./wb-fail.ts";
import type { BoardIssue, BoardRow } from "./wb-shell-types.d.ts";

/** What the read reads or writes on the board component. */
type ReadingBoard = {
  $store: AlpineMagics["$store"];
  boardRefreshing: boolean;
  _boardPending: boolean;
  _boardLoadedAt: number;
  BOARD_FOLD_TIMEOUT_MS: number;
  kanbanSel: number | null;
  kanbanOpen: boolean;
  loadPlan(slug: string | null): Promise<void>;
  loadIssueDetail(number: number): Promise<void>;
  boardRowToIssue(row: BoardRow): BoardIssue;
  loadBoard(): Promise<void>;
};

export async function loadBoard(board: ReadingBoard) {
  const slug = board.$store.projects.openSlug ?? "";
  if (slug === "") return;
  // A fold in flight: remember the trigger. Dropping it loses a project
  // switch and a label write (an older fold reverts the optimistic edit).
  if (board.boardRefreshing) {
    board._boardPending = true;
    return;
  }
  board.boardRefreshing = true;
  board._boardPending = false;
  board._boardLoadedAt = Date.now();
  board.$store.board.boardReadStarted(slug);
  // The ready plan rides every board trigger. NOT awaited: a plan read
  // must never delay the rows.
  void board.loadPlan(board.$store.projects.openSlug);
  try {
    const reply = await boardFold(slug, board.BOARD_FOLD_TIMEOUT_MS);
    if (WBFail.isError(reply)) {
      const msg = WBFail.failed(reply, "Could not load the board.");
      board.$store.board.boardReadFailed(slug, msg);
      board.$store.modals.flash(msg);
      return;
    }
    const fold = readFold(reply.board, (r) => board.boardRowToIssue(r));
    board.$store.board.boardReadOk(slug, fold.issues, fold.colors);
    // Fold rows carry `body: ""`: re-merge the open drawer's detail or it
    // goes blank on every refresh.
    if (board.kanbanSel != null) void board.loadIssueDetail(board.kanbanSel);
  } catch {
    board.$store.board.boardReadFailed(slug, "Could not load the board.");
    board.$store.modals.flash("Could not load the board.");
  } finally {
    board.boardRefreshing = false;
    // Exactly ONE follow-up for whatever was coalesced away, or for a
    // project that changed underneath this fold. `_boardPending` is cleared
    // by the recursive call before it awaits, so this settles.
    // oxlint-disable-next-line typescript/no-unnecessary-condition -- another call sets it
    if (board._boardPending || board.$store.projects.openSlug !== slug) {
      board._boardPending = false;
      if (board.kanbanOpen) void board.loadBoard(); // it reads the open project
    }
  }
}
