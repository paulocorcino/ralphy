// The words of a value that is not known: the one dash and the reason texts the
// load summary, the Resources tab and the Top consumers table share.

/** Why a value is not known: the reason words of `machine/wire.rs`. */
export type UnknownReason =
  | "not_allowed"
  | "timed_out"
  | "not_supported"
  | "failed"
  | "first_reading"
  | "no_gpu";

/** The text of a value that is not known. */
export const DASH = "—";

/** The words for a reason, as the tooltip and the summary give it. */
export function reasonText(reason: UnknownReason | undefined): string {
  switch (reason) {
    case "not_allowed":
      return "Not allowed by the system";
    case "timed_out":
      return "The system did not answer in time";
    case "not_supported":
      return "Not given by this system";
    case "failed":
      return "The read failed";
    case "first_reading":
      return "Waiting for the second reading";
    case "no_gpu":
      return "GPU not supported";
    case undefined:
      return "Not known";
    default: {
      const word: never = reason;
      return String(word);
    }
  }
}
