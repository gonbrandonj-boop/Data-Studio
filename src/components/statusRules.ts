// What the status line says of the client in front: the client, its format profile, the server folder and the
// databases linked to it, whether this PC is guarded as a live game's, and the unsaved work. Each says what is known,
// and says so when it is not known or not read yet: never a guess. Pure: no React, no store.
import type { Setup } from "../lib/legacy/setupApi";

export type Tone = "plain" | "ok" | "warn" | "risk" | "unknown";
/** Where a press on an indicator goes: the client's own page, one of its roots, or a tab of the right drawer. */
export type Go = "client" | "profile" | "server" | "databases" | "changes";

export interface Indicator {
  id: "client" | "profile" | "server" | "database" | "guard" | "unsaved";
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
  if (facts.unsaved > 0) out.push({ id: "unsaved", text: `${facts.unsaved} unsaved`, tone: "warn", keep: true, go: "changes", title: `${facts.unsaved} open document${facts.unsaved === 1 ? " has" : "s have"} unsaved work. Nothing is written until you save.` });
  return out;
}
