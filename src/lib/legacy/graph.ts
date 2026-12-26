// What refers to what in an open old client (src-tauri checks/graph.rs): the index a client's "what uses this", its
// impact preview and its search of texts are answered from. The index is read once per client as a job that Cancel
// stops, and again once a table of the client changed: nothing here shows an answer of the tables as they were.
import { invoke } from "@tauri-apps/api/core";
import type { LabelTarget, Step } from "../api";
import type { BrokenLink, LinkTable } from "../links";
import { useApp } from "../../stores/app";

/** A record as a list names it. `there`: a row of the client is it. */
export interface Seen { target: LabelTarget; key: number; name: string | null; there: boolean }

/** How a reference stands (docs/DEPENDENCIES.md). */
export type LinkState = "found" | "missing" | "notIndexed" | "namedOnly" | "notConnected";

/** One reference: the row that holds it, the record that row is, the record it names, and how it stands. */
export interface Line extends BrokenLink { holder: Seen | null; to: Seen; state: LinkState }

/** Something the studio does not follow: never counted, always said. `side`: something may name the record
 *  (`namesIt`), the record names it (`itNames`), or it is a remark on the rules (`note`). */
export interface Gap { about: LabelTarget; why: "noRule" | "server" | "text" | "files" | "maps"; side: "namesIt" | "itNames" | "note"; what: string }

export interface Unread { title: string; why: string }

export interface Uses {
  node: Seen;
  tables: LinkTable[];
  out: Line[];
  outFound: number;
  into: Line[];
  intoFound: number;
  unread: Unread[];
  gaps: Gap[];
  /** Nothing is unread and nothing is left out: only then is "none" the whole answer. */
  complete: boolean;
}

/** `level`: "breaks", it names the changed record itself; "follows", it names a record that breaks or follows. */
export interface ImpactHit extends Line { depth: number; level: "breaks" | "follows"; through: Seen[] }

export interface Impact {
  node: Seen;
  /** How many records change together; `node` is the first of them. */
  nodes: number;
  tables: LinkTable[];
  hits: ImpactHit[];
  breaks: number;
  follows: number;
  records: number;
  cut: boolean;
  unread: Unread[];
  gaps: Gap[];
  complete: boolean;
}

/** An edit that may take a record away (src-tauri checks/guard.rs `ChangeAsked`). */
export type ChangeAsked = { op: "remove"; list: Step[]; rows: number[] } | { op: "set"; path: Step[]; text: string };

/** What there is to say before such an edit is made (`Asked`). `token`: the edit sent again with it is made.
 *  `known` false: the client's index is not of its tables as they are, and nothing else here is known. `gone`: the
 *  records that would be no more (the first few of `goneCount`); `kept`: those another row of the table still is.
 *  `now`, `taken`: for another number, the record the row would be, and whether a row is that record already.
 *  `gaps`: the kinds of reference that name such a record by number and are not read. */
export interface Asked { token: string; archiveId: number; op: "remove" | "renumber"; known: boolean; gone: Seen[]; goneCount: number; kept: number; now: Seen | null; taken: boolean; impact: Impact | null; gaps: Gap[] }

export interface TextHit extends BrokenLink { holder: Seen | null; language: string; field: string; snippet: string; whole: boolean }

export interface Texts { hits: TextHit[]; more: boolean; found: number; searched: number; languages: string[]; tables: LinkTable[]; unread: Unread[] }

export interface Built { archiveId: number; serial: number; tables: number; unread: number; records: number; links: number; texts: number; tookMs: number }

/** `built` null: no index since the client was opened. `stale`: a table changed since it was read. */
export interface Indexed { archiveId: number; built: Built | null; stale: boolean }

/** `found` null: the client has no index yet. */
export interface Answer<T> { indexed: Indexed; found: T | null }

export interface RecordRow { table: LinkTable; list: string; row: number }

/** How a file a row names stands (src-tauri checks/files/uses.rs): `added`, the change list adds it and it is not
 *  saved; `fallback`, it is not there and the file the game takes in its place is. */
export type FileState = "found" | "added" | "fallback" | "missing";

/** A file a row names. `entry`: the client's file that is it (or stands in for it), to open. `through`: the picks
 *  that lead from the record to the row that names it; none, the record's own row names it. */
export interface FileLine { table: number; path: Step[]; what: string; file: string; state: FileState; archiveId: number | null; entry: number | null; entryName: string | null; formatId: string | null; fallback: string | null; through: string[] }

/** A model a row picks. `notIndexed`: the list it picks from is not in the client or could not be read. */
export interface ModelLine { table: number; path: Step[]; source: string; model: number; state: "found" | "missing" | "notIndexed"; catalog: number | null; list: string; row: number | null }

export interface RecordFiles { tables: LinkTable[]; files: FileLine[]; filesFound: number; missing: number; models: ModelLine[]; unread: Unread[]; complete: boolean }

/** A row that names a file: itself (`direct`), or by the picks in `through`. */
export interface FileUser { table: number; path: Step[]; direct: boolean; through: string[] }

export interface FileNamedBy { tables: LinkTable[]; file: string; rows: FileUser[]; found: number; unread: Unread[]; complete: boolean }

/** One text field of a record's row in every language of its table; `text` null: that language has none here. */
export interface TextLine extends BrokenLink { field: string; texts: { language: string; text: string | null }[] }

export interface RecordTexts { tables: LinkTable[]; lines: TextLine[]; found: number; missing: number; unread: Unread[] }

/** A map file that was read (src-tauri checks/maps.rs). `entry` null: a file of the linked server folder. */
export interface MapFile { title: string; kind: "world" | "server"; archiveId: number | null; entry: number | null; formatId: string | null }

/** Whether a server's maps were read: `linked`, a server Data folder is linked to the client; `why`, why not. */
export interface ServerSide { linked: boolean; why: string | null; maps: number }

export interface RecordMaps { maps: MapFile[]; lines: { map: number; times: number; places: string[] }[]; found: number; worlds: number; server: ServerSide; unread: Unread[] }

/** The records a map file names; `map` false: the file is no map that was read. */
export interface MapNames { map: boolean; lines: { to: Seen; state: LinkState; times: number; places: string[] }[]; found: number; unread: Unread[] }

export const graphApi = {
  build: (id: number) => invoke<number>("legacy_graph_build", { id }),
  state: (ids: readonly number[]) => invoke<Indexed[]>("legacy_graph_state", { ids }),
  uses: (id: number, target: LabelTarget, key: number) => invoke<Answer<Uses>>("legacy_uses", { id, target, key }),
  impact: (ids: readonly number[], target: LabelTarget, key: number) => invoke<Answer<Impact>[]>("legacy_impact", { ids, target, key }),
  /** What there is to say before `change` is made on an open table; null: nothing, the edit goes on by itself. */
  changeImpact: (tableId: number, change: ChangeAsked) => invoke<Asked | null>("table_change_impact", { tableId, change }),
  findText: (id: number, text: string, language: string | null) => invoke<Answer<Texts>>("legacy_find_text", { id, text, language }),
  /** The records the rows at these stored places of an open table's list are; null where no id elsewhere names them. */
  rowsRecords: (tableId: number, list: string, rows: readonly number[]) => invoke<{ archiveId: number; records: [LabelTarget, number][] } | null>("legacy_rows_records", { tableId, list, rows }),
  /** The rows a record is in a client: the table, its list and the row's stored place; the first is the one the game takes. */
  recordRows: (id: number, target: LabelTarget, key: number) => invoke<Answer<RecordRow[]>>("legacy_record_rows", { id, target, key }),
  recordFiles: (id: number, target: LabelTarget, key: number) => invoke<Answer<RecordFiles>>("legacy_record_files", { id, target, key }),
  recordTexts: (id: number, target: LabelTarget, key: number) => invoke<Answer<RecordTexts>>("legacy_record_texts", { id, target, key }),
  recordMaps: (id: number, target: LabelTarget, key: number) => invoke<Answer<RecordMaps>>("legacy_record_maps", { id, target, key }),
  fileNamedBy: (id: number, entry: number) => invoke<Answer<FileNamedBy>>("legacy_file_named_by", { id, entry }),
  mapNames: (id: number, entry: number) => invoke<Answer<MapNames>>("legacy_map_names", { id, entry }),
  /** What a change of several records together reaches. `gone`: their rows are removed. */
  impactOf: (id: number, nodes: readonly [LabelTarget, number][], gone: boolean) => invoke<Answer<Impact>>("legacy_impact_of", { id, nodes, gone }),
};

/** Whether an answer is of the client's tables as they are now. */
export const isCurrent = (i: Indexed): boolean => i.built !== null && !i.stale;

/** The builds under way, by client: who asks meanwhile waits for the same one. */
const building = new Map<number, Promise<void>>();

/** Resolves once the job is done; rejects with why when it failed or was cancelled. */
function finished(jobId: number): Promise<void> {
  return new Promise((resolve, reject) => {
    const look = (): boolean => {
      const done = useApp.getState().jobs[jobId]?.finished;
      if (!done) return false;
      if (done.ok) resolve();
      else reject(new Error(done.cancelled ? "Reading the client's tables was cancelled, so nothing of it is shown" : done.message));
      return true;
    };
    if (look()) return;
    const stop = useApp.subscribe(() => look() && stop());
  });
}

/** Has each of the open old clients `ids` indexed as its tables are now: one that has no index, or whose tables
 *  changed since, is read again (a job in Jobs, which Cancel stops). Resolves once all are; rejects with why not. */
export async function ensureIndexed(ids: readonly number[]): Promise<void> {
  if (!ids.length) return;
  const now = await graphApi.state(ids);
  await Promise.all(
    now.filter((i) => !isCurrent(i)).map((i) => {
      const under = building.get(i.archiveId);
      if (under) return under;
      const build = graphApi
        .build(i.archiveId)
        .then(finished)
        .finally(() => building.delete(i.archiveId));
      building.set(i.archiveId, build);
      return build;
    }),
  );
}
