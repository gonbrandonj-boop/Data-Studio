// A review's save as one plan (src-tauri/src/legacy/db/review.rs): what would be written, where and on what, before
// anything is; the save of exactly that plan; and every place it wrote to read again.

import { invoke } from "@tauri-apps/api/core";
import type { StageResult, Step, TableChange, TableState } from "../api";
import { readAgain } from "./dbChoice";
import type { MobEdits, Pick, RowAdd, Saved } from "./dbApi";

export type Named = [TableChange["kind"], Step[]];

/** What a review asks to be saved, and where. `seen`: the table's state the review showed. `file.seen`: the server's
 *  file as the review read it. */
export interface Asked {
  seen: number;
  client: Named[];
  file: { keep: Named[]; seen: string } | null;
  database: { index: number; picks: Pick[]; extra: MobEdits[]; adds: RowAdd[] } | null;
}

/** One change a plan saves. `server`: what the server's file holds there now, where the change goes into it: with
 *  `was` and `now`, the three values of a conflict. */
export interface PlanChange {
  kind: TableChange["kind"];
  path: Step[];
  row: string | null;
  name: string | null;
  field: string;
  was: string;
  now: string;
  client: boolean;
  file: boolean;
  server: string | null;
}

/** One place a plan writes to. `of`: what that place is of now; `startAgain`: what must be started again to read it,
 *  as far as that is known. A database: `server` tells two servers with a database of one name apart; `picks`: each
 *  value sent, with what both sides held when the plan was made; `extra` and `adds`: the values only the server has
 *  and the rows added; `rows`: the rows the statements must write. */
export type Destination =
  | { kind: "client"; changes: number; of: string; startAgain: string }
  | { kind: "file"; name: string; path: string; changes: number; of: string; startAgain: string }
  | { kind: "database"; index: number; server: string; database: string; user: string; picks: Pick[]; extra: MobEdits[]; adds: RowAdd[]; statements: string[]; rows: number; values: number; added: number; of: string; writing: boolean; startAgain: string };

/** `id`: the SHA-256 of all the rest. `left`: the table's unsaved changes the plan leaves unsaved. */
export interface ReviewPlan {
  id: string;
  table: string;
  revision: number;
  changes: PlanChange[];
  left: number;
  destinations: Destination[];
}

/** One place read again after a save. A check that could not be made is not `ok`. */
export interface Check {
  destination: Destination["kind"];
  ok: boolean;
  how: string;
  wrong: string[];
}

/** What the server's own file took. `state`: null when the table was closed meanwhile. */
export interface FileDone { message: string; kept: string | null; state: TableState | null; edited: string | null }

export interface Applied {
  plan: ReviewPlan;
  staged: StageResult | null;
  file: FileDone | null;
  database: Saved | null;
  /** Null: the table was closed meanwhile (the save stands). */
  state: TableState | null;
  checks: Check[];
  /** What the save did not do as planned though it wrote. */
  notes: string[];
  /** Where the record of the save is kept, or why it is not: the save stands either way. */
  record: string | null;
  recordProblem: string | null;
}

export const reviewApi = {
  /** Reading only: nothing is written. */
  plan: (tableId: number, asked: Asked) => invoke<ReviewPlan>("legacy_review_plan", { tableId, asked }),
  /** Saves the plan `id`; refused, with nothing sent, when the plan of `asked` is another one by now. */
  apply: (tableId: number, asked: Asked, id: string) => invoke<Applied>("legacy_review_apply", { tableId, asked, id }).finally(readAgain),
  /** Reads every place of the plan again, for what the plan says was sent. */
  verify: (tableId: number, plan: ReviewPlan) => invoke<Check[]>("legacy_review_verify", { tableId, plan }),
};
