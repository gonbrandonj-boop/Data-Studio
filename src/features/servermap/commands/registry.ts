// The map tab's commands as one typed list (catalog.json, which `data-studio.exe --map-commands` prints too), and a
// proposal read at the boundary: its size, its title and plan, at most so many commands, each a known name with known
// arguments of the right kind and in range. A command that fails is kept, with its reason, and cannot be approved; a
// proposal that fails as a whole is refused in words. Pure: the catalogue is given, so the tests read the same file.

export type ArgType = "number" | "text" | "bool" | "choice" | "things" | "points" | "box";
export interface ArgSpec { name: string; type: ArgType; min?: number; max?: number; whole?: boolean; values?: string[]; optional?: boolean; words: string }
export interface CommandSpec { name: string; words: string; args: ArgSpec[] }
export interface Catalog { version: number; words: string; limits: { bytes: number; title: number; plan: number; commands: number; files: number; places: number }; commands: CommandSpec[] }

/** A row of either half, as the commands name it: a server list, or a client layer (`pl:2`, `npcs`, `music`...). */
export interface Thing { half: "server" | "client"; list: string; row: number }
export interface Box { x0: number; z0: number; x1: number; z1: number }
export type Value = number | string | boolean | Thing[] | [number, number][] | Box;
export interface Command { name: string; args: Record<string, Value> }
export type Checked = { ok: true; command: Command } | { ok: false; name: string; why: string };
export interface Proposal { title: string; plan: string; commands: Checked[] }

/** The most rows a command names; the catalogue's `max` of each list argument is lower still. */
const MOST_ROW = 1_000_000;
const LIST_NAME = /^[A-Za-z_][A-Za-z0-9_:]{0,39}$/;
/** Control characters and line breaks: no text argument holds one. */
const CONTROL = /[\u0000-\u001f\u007f-\u009f\u2028\u2029]/;

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
const plain = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n);

function inRange(spec: ArgSpec, n: unknown, what = spec.name): string | null {
  if (!plain(n)) return `${what} is not a number`;
  if (spec.whole && !Number.isInteger(n)) return `${what} must be a whole number`;
  if ((spec.min !== undefined && n < spec.min) || (spec.max !== undefined && n > spec.max)) return `${what} must be from ${spec.min} to ${spec.max}`;
  return null;
}

/** One argument checked against its spec: the value, or why not. */
function argOf(spec: ArgSpec, v: unknown): { value: Value } | { why: string } {
  const n = spec.name;
  switch (spec.type) {
    case "number": {
      const why = inRange(spec, v);
      return why ? { why } : { value: v as number };
    }
    case "text":
      if (typeof v !== "string") return { why: `${n} is not text` };
      if (!v.trim()) return { why: `${n} is empty` };
      if (CONTROL.test(v)) return { why: `${n} holds a control character or a line break` };
      return v.length > (spec.max ?? 0) ? { why: `${n} is longer than ${spec.max} characters` } : { value: v };
    case "bool":
      return typeof v === "boolean" ? { value: v } : { why: `${n} is not true or false` };
    case "choice":
      return typeof v === "string" && spec.values?.includes(v) ? { value: v } : { why: `${n} must be one of ${spec.values?.join(", ")}` };
    case "things": {
      if (!Array.isArray(v) || v.length === 0) return { why: `${n} is not a list of rows` };
      if (v.length > (spec.max ?? 0)) return { why: `${n} names more than ${spec.max} rows` };
      const out: Thing[] = [];
      for (const t of v) {
        if (!isObject(t) || (t.half !== "server" && t.half !== "client")) return { why: `each of ${n} needs half "server" or "client"` };
        if (typeof t.list !== "string" || !LIST_NAME.test(t.list)) return { why: `each of ${n} needs a list name` };
        if (!plain(t.row) || !Number.isInteger(t.row) || t.row < 0 || t.row > MOST_ROW) return { why: `each of ${n} needs a row from 0` };
        out.push({ half: t.half, list: t.list, row: t.row });
      }
      return { value: out };
    }
    case "points": {
      if (!Array.isArray(v)) return { why: `${n} is not a list of [x, z]` };
      if (v.length < (spec.min ?? 1) || v.length > (spec.max ?? 0)) return { why: `${n} needs ${spec.min} to ${spec.max} points` };
      const out: [number, number][] = [];
      for (const p of v) {
        if (!Array.isArray(p) || p.length !== 2) return { why: `each of ${n} is [x, z]` };
        const why = inRange({ ...spec, min: 0, max: 8192, whole: false }, p[0], `x of ${n}`) ?? inRange({ ...spec, min: 0, max: 8192, whole: false }, p[1], `z of ${n}`);
        if (why) return { why };
        out.push([p[0] as number, p[1] as number]);
      }
      return { value: out };
    }
    case "box": {
      if (!isObject(v)) return { why: `${n} is not { x0, z0, x1, z1 }` };
      for (const k of ["x0", "z0", "x1", "z1"] as const) {
        const why = inRange(spec, v[k], `${k} of ${n}`);
        if (why) return { why };
      }
      const [x0, z0, x1, z1] = [v.x0, v.z0, v.x1, v.z1] as number[];
      if (x1! <= x0! || z1! <= z0!) return { why: `${n} needs x1 above x0 and z1 above z0` };
      return { value: { x0: x0!, z0: z0!, x1: x1!, z1: z1! } };
    }
  }
}

/** One command of a proposal checked against the catalogue. */
export function checkCommand(catalog: Catalog, raw: unknown): Checked {
  if (!isObject(raw) || typeof raw.name !== "string") return { ok: false, name: "?", why: "A command needs a name" };
  const name = raw.name.slice(0, 40), spec = catalog.commands.find((c) => c.name === raw.name);
  if (!spec) return { ok: false, name, why: `There is no command "${name}": data-studio.exe --map-commands lists them` };
  const given = raw.args === undefined ? {} : raw.args;
  if (!isObject(given)) return { ok: false, name, why: "args is not an object" };
  const unknown = Object.keys(given).find((k) => !spec.args.some((a) => a.name === k));
  if (unknown !== undefined) return { ok: false, name, why: `${name} takes no argument "${unknown.slice(0, 40)}"` };
  const args: Record<string, Value> = {};
  for (const a of spec.args) {
    if (given[a.name] === undefined || given[a.name] === null) {
      if (a.optional) continue;
      return { ok: false, name, why: `${a.name} is missing` };
    }
    const got = argOf(a, given[a.name]);
    if ("why" in got) return { ok: false, name, why: got.why };
    args[a.name] = got.value;
  }
  if (name === "scatter") {
    const b = args.box as Box, about = (((b.x1 - b.x0) * (b.z1 - b.z0)) / 10000) * (args.density as number);
    if (about > catalog.limits.places) return { ok: false, name, why: `The rule would make about ${Math.round(about)} places: at most ${catalog.limits.places} a command` };
  }
  return { ok: true, command: { name, args } };
}

/** A proposal's text read: refused in words when it is too large, not JSON, or lacks its title, plan or commands. */
export function parseProposal(catalog: Catalog, text: string): Proposal | string {
  const { limits } = catalog;
  if (new TextEncoder().encode(text).length > limits.bytes) return `A proposal is at most ${limits.bytes} bytes`;
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return "The proposal is not JSON";
  }
  if (!isObject(raw)) return "A proposal is an object { title, plan, commands }";
  const { title, plan, commands } = raw;
  if (typeof title !== "string" || !title.trim() || title.length > limits.title) return `A proposal needs a title of 1 to ${limits.title} characters`;
  if (typeof plan !== "string" || !plan.trim() || plan.length > limits.plan) return `A proposal needs a plan of 1 to ${limits.plan} characters, shown before its commands`;
  if (!Array.isArray(commands) || commands.length === 0 || commands.length > limits.commands) return `A proposal needs 1 to ${limits.commands} commands`;
  return { title: title.trim(), plan: plan.trim(), commands: commands.map((c) => checkCommand(catalog, c)) };
}

/** A command in words, for its line in the panel. */
export function commandWords(c: Command): string {
  const shown = Object.entries(c.args).map(([k, v]) => {
    if (Array.isArray(v) && v.length && typeof v[0] === "object" && !Array.isArray(v[0])) return `${k}: ${(v as Thing[]).map((t) => `${t.half} ${t.list} ${t.row}`).join(", ")}`;
    // Every value in full: the approval is of what is shown, so nothing is cut or summed up.
    if (Array.isArray(v)) return `${k}: ${JSON.stringify(v)}`;
    if (typeof v === "object") return `${k}: ${v.x0},${v.z0} to ${v.x1},${v.z1}`;
    return `${k}: ${JSON.stringify(v)}`;
  });
  return `${c.name.replace(/_/g, " ")} (${shown.join("; ")})`;
}
