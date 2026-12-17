// What the studio says about a folder of extracted files, and what it asks when an Undo is refused with a question. Pure.
import type { CutOff } from "./api";
import type { ClientFacts } from "./legacy/openApi";

const QUESTIONS: Record<string, { title: string; yes: string }> = {
  undo_here: { title: "Undo it only in this table?", yes: "Undo it only here" },
  redo_here: { title: "Redo it only in this table?", yes: "Redo it only here" },
};

/** The question of a refused Undo or Redo, and the `token` a yes sends back; null for any other error. */
export function undoQuestion(e: unknown): { title: string; text: string; yes: string; token: string } | null {
  const { code, message, token } = (e ?? {}) as { code?: string; message?: string; token?: string };
  const q = QUESTIONS[code ?? ""];
  return q && token ? { ...q, text: message ?? "", token } : null;
}

/** When a file was kept, in ms, from its folder's name (`2026-12-08 10-15-00 UTC`, with a number behind it for more than one a second); null for another name. */
export function keptAt(time: string): number | null {
  const at = /^(\d{4}-\d\d-\d\d) (\d\d)-(\d\d)-(\d\d) UTC/.exec(time);
  return at && Date.parse(`${at[1]}T${at[2]}:${at[3]}:${at[4]}Z`);
}

/** A file a write was cut off at. `when`: the time it began, as the screen shows it. */
export function cutOffText(c: Omit<CutOff, "atMs">, when: string): string {
  if (!c.back)
    return `${c.name} is missing: it was being written when the studio was ended (${when}), and the version from before was not found in “Kept files…”. Nothing was changed. That version should be in your folder as ${c.left}: rename it to get it back.`;
  const now = c.missing ? "The version from before is back in your folder." : "Your folder does not have the new version.";
  const kept = c.whole === null ? "" : c.whole ? " The new version is in “Kept files…”." : " What was written of it is in “Kept files…”: it may be incomplete.";
  return `${c.name} was being written when the studio was ended (${when}). ${now}${kept}`;
}

/** The files the lists leave out; null when all are shown. */
export function leftOutText({ leftOut, leftOutNames }: Pick<ClientFacts, "leftOut" | "leftOutNames">): string | null {
  if (leftOut === 0) return null;
  const more = leftOut > leftOutNames.length ? ", …" : "";
  return `${leftOut.toLocaleString("en-US")} ${leftOut === 1 ? "file or link is" : "files or links are"} not shown, because the game could not load ${leftOut === 1 ? "it by name or it is a key file" : "them by name or they are key files"}: ${leftOutNames.join(", ")}${more}`;
}
