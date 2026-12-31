/* ---------------------------------------------------------------------------
   The access token of the Security dialog: its replacement (ADR-0032 amendment
   §B). The daemon ends every login with it, and it costs a fresh code once an
   authenticator app is linked.
   --------------------------------------------------------------------------- */
import type { AlpineMagics } from "./wb-alpine.ts";
import { NO_ANSWER } from "./wb-security-app.ts";

/** The members of the dialog that the token replacement reads and calls. */
export type TokenDialog = {
  $store: AlpineMagics["$store"];
  securityForm: { stepUpError: string; tokenReplaced: boolean };
  askFreshCode(label: string): Promise<string | null>;
  stepUpBody(fields: Record<string, string>, code: string): string;
  noteStepUpRefusal(r: Response): Promise<void>;
};

export async function replaceToken(dialog: TokenDialog) {
  const { connection, modals } = dialog.$store;
  const form = dialog.securityForm;
  const hasLogin = connection.security.policy === "session";
  const ends = hasLogin ? " Every browser that logged in must log in again." : "";
  const sure = await modals.askConfirm({
    title: "Replace the access token?",
    message: `The old token stops working.${ends}`,
    confirmLabel: "Replace token",
    danger: true,
  });
  if (!sure) return;
  form.stepUpError = "";
  form.tokenReplaced = false;
  const code = await dialog.askFreshCode("replace the access token");
  if (code === null) return;
  try {
    const r = await fetch("/api/security/token/remint", {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      body: dialog.stepUpBody({}, code),
    });
    if (!r.ok) {
      await dialog.noteStepUpRefusal(r);
      return;
    }
  } catch {
    form.stepUpError = NO_ANSWER;
    return;
  }
  if (hasLogin) void connection.logOff();
  else form.tokenReplaced = true;
}
