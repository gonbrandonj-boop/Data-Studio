// What the pair view (PairView.tsx) does, apart from drawing it, so the tests run
// it. As LegacyMapEdit's commitNow, a value being typed into a side's box is kept as an edit before anything
// else runs (Save both, a Use, another cell or page, the view closing), once; the tab keeps it as its draft meanwhile,
// and its close counts it until its edit is in. Save both asks first. A save refused because a file changed
// elsewhere shows the pair's edits, kept, with the choice to apply them to the files as they are now or drop them
// (asked first, naming how many). Every call runs in turn, after the ones asked before it, also once the view closed.

import { invoke } from "@tauri-apps/api/core";
import { errorMessage, type CellView, type GridView, type Only, type Step, type TableState } from "../../lib/api.ts";
import type { ClientChanges } from "../../lib/legacy/editApi";
import { inTurn } from "../../lib/legacy/mapEditApi.ts";
import { placeWords, type FileBeside, type PairKind } from "./pairs.ts";

export type Side = "client" | "server" | "both";

interface Difference {
  list: Step[];
  row: number | null;
  column: string;
  at: string;
}

/** An edit of the pair not saved yet, by row and column (legacy/pairs_edits.rs). */
interface PairEdit {
  side: Side;
  list: Step[];
  row: number | null;
  column: string;
  at: string;
  value: string;
}

export interface PairState {
  dirty: boolean;
  differences: Difference[];
  all: number;
  edits: PairEdit[];
  /** Why the last save was refused because a file changed elsewhere. */
  stale: string | null;
  /** The edits the last apply could not apply, in words. */
  left: string[];
  /** The code page both files' texts are read and written in: the one the client's table opens in. */
  codePage?: string;
  /** Nothing settled that page: texts past plain letters may be shown, and so written, wrong. */
  pageUnsure?: boolean;
}

/** What the pair says when its code page is a guess, or null. Texts typed here go into two files in that page. */
export const pageGuess = (state: Pick<PairState, "codePage" | "pageUnsure">): string | null =>
  state.pageUnsure && state.codePage
    ? `Nothing settles the code page of this table, so both files are read and written as ${state.codePage}. If names read wrong here, close this, open the client's table and choose its code page there first.`
    : null;

export interface PairOpened {
  pair: number;
  kind: PairKind;
  client: string;
  server: string;
  state: PairState;
}

export interface PairGrid {
  grid: GridView;
  server: CellView[][];
  same: boolean[][];
}

export interface PairSaved {
  message: string;
  kept: string | null;
  changes: ClientChanges | null;
}

export const pairsApi = {
  open: (id: number, kind: PairKind) => invoke<PairOpened>("legacy_pair_open", { id, kind }),
  view: (pair: number, path: Step[], offset: number, limit: number, differing: boolean) =>
    invoke<PairGrid>("legacy_pair_view", { pair, path, offset, limit, differing }),
  set: (pair: number, side: Side, path: Step[], text: string) => invoke<PairState>("legacy_pair_set", { pair, side, path, text }),
  use: (pair: number, from: Side, path: Step[]) => invoke<PairState>("legacy_pair_use", { pair, from, path }),
  save: (pair: number) => invoke<PairSaved>("legacy_pair_save", { pair }),
  renew: (pair: number, keep: boolean) => invoke<PairState>("legacy_pair_renew", { pair, keep }),
  close: (pair: number) => invoke<void>("legacy_pair_close", { pair }),
  /** The server's own file beside the unsaved changes of the client's table `tableId`; nothing is changed. */
  review: (tableId: number) => invoke<FileBeside>("legacy_pair_review", { tableId }),
  /** The changes `only` names into the server's file read as `seen`, and with `client` into the client's change list:
   *  both or neither. The others stay in the table, unsaved. */
  reviewSave: (tableId: number, only: Only, client: boolean, seen: string) =>
    invoke<PairSaved & { state: TableState }>("legacy_pair_review_save", { tableId, only, client, seen }),
};

/** The cell picked: its row in the grid, its column, and its full path. */
export interface Picked {
  row: number;
  column: number;
  path: Step[];
}

/** A value being typed into one side's box: where, what the cell held, and whether it is on its way as an edit. */
export interface Typing {
  side: "client" | "server";
  path: Step[];
  text: string;
  was: string;
  sent?: boolean;
}

/** What the tab keeps while its view is closed: where it was, the value being typed, how many edits the pair holds. */
export interface PairDraft {
  path: Step[];
  offset: number;
  differing: boolean;
  picked: Picked | null;
  typing: Typing | null;
  edits: number;
}

export const NO_PAIR_DRAFT: PairDraft = { path: [], offset: 0, differing: false, picked: null, typing: null, edits: 0 };

/** The words a close asks with: how many edits are not saved, the value being typed counted until its edit is in. */
export function pendingWords(edits: number, typing: Typing | null): string | null {
  const n = edits + (typing && typing.text !== typing.was ? 1 : 0);
  return n ? `${n} ${n === 1 ? "edit that is" : "edits that are"} not saved` : null;
}

export const samePath = (a: Step[], b: Step[]) => a.length === b.length && a.every((s, i) => s === b[i]);

/** Where the picked cell's row stands among the rows shown now: found by the row's own step in the pick's path, never
 *  by where it stood when it was picked. A filter, another page or a value used moves the rows under a pick, and what
 *  is shown, typed or used beside it must be that row's. -1 when the row is not among those shown, or the pick is of
 *  another list. */
export function pickedRow(rows: readonly { step: Step }[], list: Step[], picked: Pick<Picked, "path">): number {
  if (picked.path.length <= list.length || !samePath(picked.path.slice(0, list.length), list)) return -1;
  const step = picked.path[list.length];
  return rows.findIndex((r) => r.step === step);
}

interface FlowDeps {
  /** The tab's key: its calls run in turn. */
  key: string;
  api: Pick<typeof pairsApi, "set" | "use" | "save" | "renew">;
  pair: () => number | null;
  draft: { get: () => PairDraft; set: (d: PairDraft) => void };
  ask: (c: { title: string; text: string; yes: string }) => Promise<boolean>;
  toast: (tone: "ok" | "error" | "info" | "warn", text: string) => void;
  /** The pair's state after a call, to show. */
  shown: (s: PairState) => void;
  /** The pair's state read again (after a save, kept or refused). */
  reopen: () => Promise<PairState>;
  saved: (r: PairSaved) => void;
}

export function pairFlow(d: FlowDeps) {
  const draft = d.draft;
  const keep = (s: PairState) => {
    draft.set({ ...draft.get(), edits: s.edits.length });
    d.shown(s);
  };
  /** `job` in turn; its answer shown, a refusal said with `about`. */
  const run = (job: (pair: number) => Promise<PairState>, about: string): Promise<void> =>
    inTurn(d.key, async () => {
      const pair = d.pair();
      if (pair === null) return;
      try {
        keep(await job(pair));
      } catch (e) {
        d.toast("error", `${about}: ${errorMessage(e)}`);
      }
    });

  /** The value being typed, kept as an edit (taken once: the blur after an Enter adds nothing); refused, its text is
   *  said in a message that stays. */
  const commit = async (): Promise<void> => {
    const t = draft.get().typing;
    if (!t || t.sent) return;
    if (t.text === t.was) return void draft.set({ ...draft.get(), typing: null });
    const sent: Typing = { ...t, sent: true };
    draft.set({ ...draft.get(), typing: sent });
    const done = (now: PairDraft, edits = now.edits) => draft.set({ ...now, typing: now.typing === sent ? null : now.typing, edits });
    await inTurn(d.key, async () => {
      try {
        const pair = d.pair();
        if (pair === null) throw new Error("the paired tables are not open");
        const s = await d.api.set(pair, t.side, t.path, t.text);
        done(draft.get(), s.edits.length);
        d.shown(s);
      } catch (e) {
        done(draft.get());
        d.toast("error", `${placeWords(t.path)} (the ${t.side}'s box): "${t.text}" was not kept: ${errorMessage(e)}`);
      }
    });
  };

  return {
    commit,
    /** Another place, page or cell: the value being typed is kept first. */
    move: async (to: Partial<Pick<PairDraft, "path" | "offset" | "differing" | "picked">>) => {
      const kept = commit();
      draft.set({ ...draft.get(), ...to });
      await kept;
    },
    pick: async (picked: Picked | null) => {
      const kept = commit();
      draft.set({ ...draft.get(), picked });
      await kept;
    },
    /** `text` into both sides: the client's box being typed there is taken as it, not kept alone first. */
    setBoth: async (path: Step[], text: string) => {
      const t = draft.get().typing;
      if (t && !t.sent && t.side === "client" && samePath(t.path, path)) draft.set({ ...draft.get(), typing: null });
      await commit();
      await run((pair) => d.api.set(pair, "both", path, text), `${placeWords(path)} was not set on both sides`);
    },
    use: async (from: Side, path: Step[]) => {
      await commit();
      await run((pair) => d.api.use(pair, from, path), `The ${from}'s ${typeof path.at(-1) === "number" ? "row" : "value"} was not used`);
    },
    save: async (words: { title: string; text: string }) => {
      await commit();
      if (!(await d.ask({ ...words, yes: "Save both" }))) return;
      await inTurn(d.key, async () => {
        const pair = d.pair();
        if (pair === null) return;
        try {
          d.saved(await d.api.save(pair));
        } catch (e) {
          d.toast("error", `The two files were not saved: ${errorMessage(e)}`);
        }
        try {
          keep(await d.reopen());
        } catch (e) {
          d.toast("error", errorMessage(e));
        }
      });
    },
    /** Both files read again: `keep`, the edits applied to them as they are now; else dropped, asked first. */
    renew: async (keepEdits: boolean) => {
      await commit();
      const n = draft.get().edits;
      const text = `The ${n} ${n === 1 ? "edit" : "edits"} of these tables are dropped, and both files are read again as they are now. This cannot be undone.`;
      if (!keepEdits && !(await d.ask({ title: "Drop the edits?", text, yes: "Drop the edits" }))) return;
      await run((pair) => d.api.renew(pair, keepEdits), keepEdits ? "The edits were not applied" : "The edits were not dropped");
    },
  };
}
