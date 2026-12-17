// The open list of problems: when the table is checked again, and which answer is about the table as it is now. Pure.
import type { Issue } from "../../lib/api";

/** The pause after the last change. */
export const RENEW_DELAY = 600;

/**
 * Checks a table for its list of problems, one check at a time. A check holds the table, so none starts between two typed
 * values. `state`: a new object after every change and save. `changing`: a change is on its way, so the host may have it
 * already and `state` not. An answer that either came in the way of is thrown away, and the table is asked again.
 */
export function issueRenewal<S>(a: {
  state: () => S;
  changing: () => boolean;
  typing: () => boolean;
  check: () => Promise<Issue[]>;
  /** `of`: the state the problems are about. `byHand`: the user asked. */
  show: (issues: Issue[], of: S, byHand: boolean) => void;
  failed: (e: unknown) => void;
}) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let open = false, asking = false, byHand = false;
  const later = () => {
    open = true;
    clearTimeout(timer);
    timer = setTimeout(() => void ask(), RENEW_DELAY);
  };
  const ask = async () => {
    if (asking || a.changing() || (a.typing() && !byHand)) return later();
    clearTimeout(timer);
    asking = true;
    const of = a.state();
    const answer = await a.check().then((issues) => ({ issues }), (error: unknown) => ({ error }));
    asking = false;
    if (!open) return;
    if (a.state() !== of || a.changing()) return later();
    clearTimeout(timer);
    const asked = byHand;
    byHand = false;
    if ("error" in answer) a.failed(answer.error);
    else a.show(answer.issues, of, asked);
  };
  return {
    /** The user asked, or a save was refused. */
    now: () => {
      open = byHand = true;
      if (!asking) void ask();
    },
    /** The table changed while the list is open. */
    later,
    close: () => {
      open = byHand = false;
      clearTimeout(timer);
    },
  };
}

/** What a save's message says of its warnings. `already`: those a map had when it was opened, told only beside new ones. */
export const warningText = (warnings: { message: string }[], already = 0): string =>
  warnings[0] ? ` ${warnings.length} warning(s)${already ? `, and ${already} it already had` : ""}: ${warnings[0].message}` : "";
