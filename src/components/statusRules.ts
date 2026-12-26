// What the status line says of the client in front: the client, its format profile, the server folder and the
// databases linked to it, whether this PC is guarded as a live game's, and the unsaved work. Each says what is known,
// and says so when it is not known or not read yet: never a guess. Pure: no React, no store.
import type { Setup } from "../lib/legacy/setupApi";

export type Tone = "plain" | "ok" | "warn" | "risk" | "unknown";
/** Where a press on an indicator goes: the client's own page, one of its roots, or a tab of the right drawer. */
/** `here`: what it speaks of is set on the page in front, and a press goes nowhere. */
/** "recovery": the table it names, else the Checkpoints page. */
export type Go = "client" | "profile" | "server" | "databases" | "changes" | "waiting" | "recovery" | "here";

/** The table of the tab in front, as far as a save of it goes. */
export interface FrontTable {
  title: string;
  /** The file on the disk it is saved over; null: a table of a client, kept in the client's change list. */
  file: string | null;
  editable: boolean;
  /** Why it takes no edits, when it takes none. */
  why: string | null;
}

export interface Indicator {
  id: "client" | "profile" | "server" | "database" | "guard" | "target" | "unsaved" | "waiting" | "recovery";
  /** A tab a press brings to the front (the table a recovery line speaks of). */
  tab?: string;
  text: string;
  tone: Tone;
  /** The explanation, in full. */
  title: string;
  /** Stays in a narrow window: it says something can be written, or is not saved. */
  keep: boolean;
  go: Go;
}

export interface StatusFacts {
  /** The client of the tab in front; null when the tab in front is of none. */
  client: { name: string; path: string; profile: string | null; version: number } | null;
  /** That client's setup as last read; undefined while it has not been read. */
  setup: Setup | undefined;
  /** "This PC runs the live game": undefined while it is being read, null when it could not be read. */
  live: boolean | null | undefined;
  /** Open documents with unsaved work. */
  unsaved: number;
  /** Changes kept in open clients' change lists and not yet written into those clients; left out: none. */
  waiting?: number;
  /** The table of the tab in front; null or left out: the tab in front is no table, or one with a save of its own (a map). */
  table?: FrontTable | null;
  /** The open tables' unsaved edits, as far as a crash goes; left out: no table holds any. */
  recovery?: RecoveryFacts;
}

/** The unsaved edits of the open tables and whether a studio that stops would still have them. A client's table is
 *  written to a journal as it is edited (src-tauri table_journal.rs); a table opened from a file on the disk has no
 *  journal. Of tables only: a scene, a model and a clip say their own on their own pages. */
export interface RecoveryFacts {
  /** Client tables with unsaved edits whose journal is being written. */
  kept: number;
  /** Client tables whose journal cannot be written right now, each with the reason the table gives. */
  trouble: { title: string; why: string; tab: string }[];
  /** Tables of a file on the disk with unsaved edits. */
  unkept: { title: string; tab: string }[];
}

/** "Recovery" in the status line (Direction D v31 has it beside the counts of unsaved work): on while every unsaved
 *  edit of a client's table is in its journal, and said plainly where one is not. Null: no table holds unsaved edits. */
export function recovery(f: RecoveryFacts): Indicator | null {
  const base = { id: "recovery", go: "recovery" } as const;
  const names = (list: { title: string }[]) => list.map((t) => t.title).join(", ");
  const files = f.unkept.length ? ` ${f.unkept.length === 1 ? `${names(f.unkept)} is a table` : `${names(f.unkept)} are tables`} opened from a file on your disk: such a table has no crash recovery, so save it to keep its edits.` : "";
  if (f.trouble.length) {
    const first = f.trouble[0]!;
    return { ...base, tab: first.tab, text: f.trouble.length === 1 ? "Recovery off: 1 table" : `Recovery off: ${f.trouble.length} tables`, tone: "risk", keep: true,
      title: `The unsaved edits of ${names(f.trouble)} are not being kept against a crash: ${first.why} The edits are in the table and a save writes them; only the copy kept for recovery is missing. The table's own page says how to try again.${files}` };
  }
  if (f.unkept.length) {
    const first = f.unkept[0]!;
    return { ...base, tab: first.tab, text: f.unkept.length === 1 ? "No recovery: 1 file" : `No recovery: ${f.unkept.length} files`, tone: "warn", keep: true, title: files.trim() };
  }
  if (f.kept === 0) return null;
  return { ...base, text: "Recovery on", tone: "ok", keep: false, title: `The unsaved edits of ${f.kept} open ${f.kept === 1 ? "table are" : "tables are"} written to this PC as they are made. If the studio stops, the table offers them again when it is next opened. Checkpoints keeps the open tables under a name of yours.` };
}

/** Where a save of the table in front writes, before anything is saved: one place, named. The status line and the
 *  title line both say it, in these words. */
export function writeTarget(table: FrontTable, client: { name: string } | null): Indicator {
  const base = { id: "target", go: "changes" } as const;
  if (!table.editable) {
    const why = table.why ? `: ${table.why}` : "";
    return { ...base, text: "Read only", tone: "plain", keep: false, title: `${table.title} takes no edits here${why}. A save of it writes nothing.` };
  }
  if (table.file !== null) {
    const name = table.file.split(/[\\/]/).pop() || table.file;
    return { ...base, text: `Save writes ${name}`, tone: "warn", keep: true, title: `Save (Ctrl+S) writes ${table.title} over the file on your disk: ${table.file}` };
  }
  const whose = client ? `the change list of ${client.name}` : "its client's change list";
  return { ...base, text: `Save goes to ${client ? `${client.name}'s` : "the"} change list`, tone: "ok", keep: true, title: `Save (Ctrl+S) keeps ${table.title} in ${whose}. The client's own files are written only by Save on the client. Review changes shows first what would go to the server's file and the database, and sends nothing before you say so.` };
}

/** Where the page in front writes when it is a client's page or one of its files, not a table: said before anything is
 *  written. A client's own files are written by one thing alone, Save in its change list (legacy/ClientChanges.tsx),
 *  which asks first; a file's page keeps its changes there or makes a new file. */
export function pageTarget(kind: "archive" | "file", client: { name: string; folder?: boolean }): Indicator {
  const base = { id: "target", go: "changes", keep: true } as const;
  const own = client.folder ? "the folder" : "the client's own files";
  if (kind === "archive")
    return { ...base, text: `Save on this page writes into ${client.name}`, tone: "warn", title: `Changes to ${client.name} wait in its change list on this page. Save there, and nothing else, writes them into ${own}; it asks first and says what it will write.` };
  return { ...base, text: `${client.name} is written only by Save on its page`, tone: "plain", title: `No button on this page writes into ${own} of ${client.name}. They are written only by Save in the change list on the client's page.` };
}

/** Where a save of the 3D scene in front writes: its project file, or no file yet. The scene's own page sets it
 *  (its Project file part), so a press goes nowhere. `file`: the file a save goes to (sceneApi `SceneView.file`). */
export function sceneTarget(title: string, file: string | null): Indicator {
  const base = { id: "target", go: "here", keep: true } as const;
  if (file === null) return { ...base, text: "In no file yet: Save asks where", tone: "unknown", title: `${title} is in no project file. Save (Ctrl+S) asks for one and writes the scene there; nothing is written before that.` };
  const name = file.split(/[\\/]/).pop() || file;
  return { ...base, text: `Save writes ${name}`, tone: "warn", title: `Save (Ctrl+S) writes ${title} into its project file on your disk: ${file}` };
}

function server(setup: Setup | undefined): Indicator {
  const base = { id: "server", keep: false, go: "server" } as const;
  if (!setup) return { ...base, text: "Server: not read yet", tone: "unknown", title: "Which server folder is linked to this client has not been read yet. Open the client's page to read it." };
  if (!setup.server) return { ...base, text: "No server folder", tone: "plain", title: "No old server's Data folder is linked to this client: its files are edited alone. Link one on the client's Server page." };
  if (setup.server.gone) return { ...base, text: "Server folder missing", tone: "warn", title: `${setup.server.path} is linked to this client but cannot be found: ${setup.server.gone}` };
  return { ...base, text: `Server: ${setup.server.name}`, tone: "ok", title: `The old server's Data folder linked to this client: ${setup.server.path}` };
}

function database(setup: Setup | undefined): Indicator {
  const base = { id: "database", go: "databases" } as const;
  if (!setup) return { ...base, text: "Database: not read yet", tone: "unknown", keep: false, title: "Which databases are set up beside this client has not been read yet. Open the client's page to read it." };
  const writing = setup.connections.filter((c) => c.state === "writing").length;
  const reading = setup.connections.filter((c) => c.state === "readOnly").length;
  const all = setup.connections.length;
  if (all === 0) return { ...base, text: "No database", tone: "plain", keep: false, title: "No database connection is set up beside this client. Nothing is read from or written to a database." };
  if (writing) return { ...base, text: `Database: WRITING${writing > 1 ? ` (${writing})` : ""}`, tone: "risk", keep: true, title: `${writing} of ${all} database connection${all === 1 ? "" : "s"} can be written to. A save there changes the database.` };
  if (reading) return { ...base, text: "Database: read only", tone: "ok", keep: false, title: `${reading} of ${all} database connection${all === 1 ? " is" : "s are"} open, read only. Nothing is written to a database.` };
  return { ...base, text: "Database: offline", tone: "plain", keep: false, title: `${all} database connection${all === 1 ? " is" : "s are"} set up and not connected.` };
}

function guard(live: boolean | null | undefined): Indicator {
  const base = { id: "guard", go: "server" } as const;
  if (live === undefined) return { ...base, text: "Live guard: checking", tone: "unknown", keep: false, title: "Reading whether this PC is taken to run the live game." };
  if (live === null) return { ...base, text: "Live guard: not known", tone: "warn", keep: true, title: "Whether this PC is taken to run the live game could not be read. A save into the server folder asks again when it is made." };
  return live
    ? { ...base, text: "Live guard on", tone: "ok", keep: false, title: "This PC is taken to run the live game: nothing that could change a live game is written from here. The switch is on the client's Server page." }
    : { ...base, text: "Live guard OFF", tone: "risk", keep: true, title: "This PC is taken to run no live game: saves into the old server's Data folder are allowed. The switch is on the client's Server page." };
}

/** The indicators, left to right. Without a client in front: only the unsaved work, if any. */
export function indicators(facts: StatusFacts): Indicator[] {
  const out: Indicator[] = [];
  const { client } = facts;
  if (client) {
    out.push({ id: "client", text: client.name, tone: "plain", keep: false, go: "client", title: `The client in front: ${client.path}` });
    out.push(
      client.profile
        ? { id: "profile", text: client.profile, tone: "plain", keep: false, go: "profile", title: `Format profile: ${client.profile}. The rules this client's files are read and written by, known from its index. A profile is a family of file formats, not an episode: it does not say which episode's game rules this client follows. Details shows what differs from the other profile, and which episode this client's own tables are in the form of.` }
        : { id: "profile", text: "Profile not known", tone: "warn", keep: true, go: "profile", title: `The number after SAH in this client's index (${client.version}) is one no known client has: its maps and models are shown by the rule that reads them and are not written.` },
    );
    out.push(server(facts.setup), database(facts.setup), guard(facts.live));
  }
  if (facts.table) out.push(writeTarget(facts.table, client));
  if (facts.unsaved > 0) out.push({ id: "unsaved", text: `${facts.unsaved} unsaved`, tone: "warn", keep: true, go: "changes", title: `${facts.unsaved} open document${facts.unsaved === 1 ? " has" : "s have"} unsaved work. Nothing is written until you save.` });
  // Saved, and still not in the client: a change list is written into its client by Save on the client's Files page
  // alone. Without this a saved table reads as done while the game's files are as they were.
  const kept = facts.recovery ? recovery(facts.recovery) : null;
  if (kept) out.push(kept);
  const waiting = facts.waiting ?? 0;
  if (waiting > 0) out.push({ id: "waiting", text: `${waiting} waiting`, tone: "warn", keep: true, go: "waiting", title: `${waiting} change${waiting === 1 ? " waits" : "s wait"} in a client's change list: saved there, not yet written into the client's own files. Save on the client's Files page writes them; it asks first.` });
  return out;
}
