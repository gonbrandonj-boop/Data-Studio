// The profile registry as the page gets it (src-tauri/src/legacy/profiles.rs) and the words its dialog shows.
// Pure: no React, no Tauri.

export interface ProfileForm {
  id: string;
  label: string;
  sealed: boolean;
  note: string | null;
}
export interface ProfileTable {
  table: string;
  forms: ProfileForm[];
  /** A custom profile names the one form; else the forms are the episode's own. */
  pinned: boolean;
}
export interface Profile {
  id: string;
  name: string;
  builtin: boolean;
  inherits: string | null;
  /** The built-in profile it stands on in the end (itself, for a built-in one). */
  base: string;
  episode: number;
  indexVersion: number;
  tables: ProfileTable[];
  notes: string;
  evidence: string;
}
export interface Diagnostic {
  profile: string;
  text: string;
}
export interface Registry {
  version: number;
  profiles: Profile[];
  diagnostics: Diagnostic[];
  folder: string;
}
export interface OtherForm {
  path: string;
  form: string;
  expected: string[];
  pinned: boolean;
}
export interface ClientProfile {
  chosen: string | null;
  profile: Profile | null;
  missing: string | null;
  /** Nobody chose it here: it is the episode set for the client's project. */
  fromProject: boolean;
  checked: number;
  other: OtherForm[];
  unread: string[];
}
export interface Imported {
  profile: Profile;
  replaces: Profile | null;
  changes: string[];
  written: boolean;
}

const tables = (n: number) => `${n} table${n === 1 ? "" : "s"}`;

/** The few words beside "Episode profile" in a client's Properties, and whether they need a look. */
export function profileShort(c: ClientProfile | null): { text: string; warn: boolean } {
  if (!c) return { text: "Reading…", warn: false };
  if (!c.chosen) return c.missing ? { text: "Not read", warn: true } : { text: "None given", warn: false };
  if (!c.profile) return { text: `${c.chosen}: not there`, warn: true };
  if (c.other.length) return { text: `${c.profile.name}: ${tables(c.other.length)} differ${c.other.length === 1 ? "s" : ""}`, warn: true };
  if (c.unread.length) return { text: `${c.profile.name}: ${tables(c.unread.length)} not read`, warn: true };
  return { text: c.profile.name, warn: false };
}

/** What the check of a client's tables against its profile found, in one sentence. */
export function checkText(c: ClientProfile): string {
  if (!c.profile) return c.missing ?? "No profile is given to this client, so its tables are not checked against one.";
  if (c.checked === 0 && c.unread.length === 0) return `${c.profile.name} says nothing of a table this client has.`;
  const all = c.checked === 1 ? "The one table checked is" : `All ${c.checked} tables checked are`;
  const said = c.other.length === 0 ? (c.checked ? `${all} in the form ${c.profile.name} expects.` : "No table was checked.") : `${tables(c.other.length)} of ${c.checked} checked ${c.other.length === 1 ? "is" : "are"} in another form than ${c.profile.name} expects.`;
  return c.unread.length ? `${said} ${tables(c.unread.length)} could not be read.` : said;
}

/** A profile's line under its name: what it stands on, and how many tables it names itself. */
export function profileLine(p: Profile, all: readonly Profile[]): string {
  if (p.builtin) return `Built in · ${tables(p.tables.length)}`;
  const on = all.find((o) => o.id === p.inherits)?.name ?? p.inherits ?? p.base;
  const own = p.tables.filter((t) => t.pinned).length;
  return `On ${on} · names ${tables(own)} itself`;
}

/** A file name a profile is exported under. */
export const exportName = (p: Profile, toml: boolean): string => `${p.id}.${toml ? "toml" : "json"}`;

/** The profiles in the order the dialog lists them: the built-in ones, then the custom ones by name. */
export function listed(all: readonly Profile[]): Profile[] {
  const custom = all.filter((p) => !p.builtin).sort((a, b) => a.name.localeCompare(b.name) || a.id.localeCompare(b.id));
  return [...all.filter((p) => p.builtin), ...custom];
}
