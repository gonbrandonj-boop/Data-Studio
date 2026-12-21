// The text editor's and the hex view's rules: which files open as text and in which
// highlighting, a file's place in words, and the rows of a hex view. Pure: no React, no Tauri.
import type { TextAt } from "../../lib/legacy/textApi.ts";
import { freeKey } from "./tabKeys.ts";

/** The extensions opened as text, as the backend has them (`config::legacy_text::TEXT_EXTENSIONS`). */
const TEXT_EXTENSIONS = ["txt", "ini", "cfg", "xml", "fx", "lua", "json", "sql"];

/** The extension of the last part of `name` (`\` or `/`), lower case; "" when it has none. */
function extensionOf(name: string): string {
  const file = name.split(/[\\/]/).pop() ?? name;
  const dot = file.lastIndexOf(".");
  return dot > 0 ? file.slice(dot + 1).toLowerCase() : "";
}

/** Whether the file `name` opens as text. */
export const isTextName = (name: string): boolean => TEXT_EXTENSIONS.includes(extensionOf(name));

/** The highlightings a client's text file is shown in. */
export type TextLanguage = "ini" | "xml" | "json" | "lua" | "sql" | "fx" | "text";

const LANGUAGES: Record<string, TextLanguage> = { ini: "ini", cfg: "ini", xml: "xml", json: "json", lua: "lua", sql: "sql", fx: "fx" };

/** The editor's highlighting for `name`: settings files as ini, XML, JSON, Lua, SQL and shader (.fx) files as what
 *  they are, the rest as plain text. A script is only ever shown: nothing here runs it. */
export const textLanguage = (name: string): TextLanguage => LANGUAGES[extensionOf(name)] ?? "text";

/** Where a text stops being what its kind asks, and what the parser said of it. */
export interface TextProblem {
  line: number;
  message: string;
}

/** The files checked as they are typed are at most this long: a longer one is not checked. */
export const CHECKED_CHARACTERS = 2 * 1024 * 1024;

/** The 1-based line of the character at `position` in `text`. */
const lineOf = (text: string, position: number): number => text.slice(0, Math.max(0, position)).split("\n").length;

const NUMBER = /-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/y;
/** A value nested deeper than this is not followed further. */
const DEEPEST = 2000;

/** Where a JSON text stops being JSON. */
class JsonStop extends Error {
  readonly at: number;
  constructor(at: number, message: string) {
    super(message);
    this.at = at;
  }
}

/**
 * Why `text` is not JSON (RFC 8259) and the line it stops at; null when it is. The browser's own parser is not asked:
 * for most mistakes it names no place.
 */
export function jsonProblem(text: string): TextProblem | null {
  let i = 0;
  const stop = (message: string): never => {
    throw new JsonStop(i, message);
  };
  const space = () => {
    while (i < text.length && " \t\r\n".includes(text[i]!)) i++;
  };
  const string = () => {
    for (i++; ; i++) {
      const c = text[i];
      if (c === undefined) stop("A text in quotes is not closed");
      else if (c === '"') return void i++;
      else if (c < " ") stop("A line break or a control character stands inside a text in quotes");
      else if (c === "\\") {
        const next = text[++i];
        if (next === "u" ? !/^[0-9a-fA-F]{4}$/.test(text.slice(i + 1, i + 5)) : !next || !'"\\/bfnrt'.includes(next)) stop("A backslash is followed by something it cannot escape");
        if (next === "u") i += 4;
      }
    }
  };
  /** A list of `item`s between `open` (already seen) and `close`, with commas between. */
  const list = (close: string, item: () => void) => {
    i++;
    space();
    if (text[i] === close) return void i++;
    for (;;) {
      item();
      space();
      if (text[i] === close) return void i++;
      if (text[i] !== ",") stop(`A comma or ${close} is expected here`);
      i++;
    }
  };
  const value = (depth: number): void => {
    space();
    const c = text[i];
    if (depth > DEEPEST) stop(`Nested deeper than ${DEEPEST} levels`);
    if (c === undefined) stop("The text ends where a value is expected");
    else if (c === "{")
      list("}", () => {
        space();
        if (text[i] !== '"') stop("A name in double quotes is expected here");
        string();
        space();
        if (text[i] !== ":") stop("A colon is expected after the name");
        i++;
        value(depth + 1);
      });
    else if (c === "[") list("]", () => value(depth + 1));
    else if (c === '"') string();
    else {
      const word = ["true", "false", "null"].find((w) => text.startsWith(w, i));
      NUMBER.lastIndex = i;
      const length = word?.length ?? NUMBER.exec(text)?.[0].length ?? 0;
      if (!length) stop(`${JSON.stringify(c)} does not start a value`);
      i += length;
    }
  };
  try {
    value(0);
    space();
    if (i < text.length) stop("Text follows the end of the value");
    return null;
  } catch (e) {
    if (e instanceof JsonStop) return { line: lineOf(text, e.at), message: e.message };
    throw e;
  }
}

/** What an XML parser's error page says (`error on line 3 at column 5: ...`), as a problem; null when it says none. */
export function xmlProblemOf(errorText: string | null | undefined): TextProblem | null {
  if (!errorText) return null;
  const m = /error on line (\d+) at column \d+: ([^\n]*)/.exec(errorText);
  return m ? { line: Number(m[1]), message: m[2]!.trim() } : { line: 1, message: errorText.trim().split("\n")[0] ?? "not well formed" };
}

/** The badge for a text that does not parse: its kind and the line, the parser's words on hover. */
export const problemWords = (language: TextLanguage, problem: TextProblem): { text: string; title: string } => ({
  text: `${language === "json" ? "Not valid JSON" : "Not well-formed XML"}: line ${problem.line}`,
  title: `${problem.message}. The file is still saved as you typed it: this only says a program that reads ${language === "json" ? "JSON" : "XML"} may refuse it.`,
});

/** A tab's key for the file `at` of the client open as `archiveId`, as text or in hex: one tab per file and view, a
 *  name beside data.sah or a server file's path in any case ([`sameLegacyFile`]). */
export const legacyFileKey = (archiveId: number, at: TextAt, hex: boolean): string =>
  `legacy:${archiveId}:${hex ? "hex" : "text"}:${"entry" in at ? `e${at.entry}` : "root" in at ? `r:${at.root}` : `s:${at.server}`}`;

/** Whether two tab keys name one file and view (Windows names a file in any case). */
export const sameLegacyFile = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

/** The tab list's change that opens the file tab `tab`: added and fronted, or the tab already showing it fronted. `now`:
 *  the key a tab would have if opened now (a tab follows its file after Refresh, `keyNow`). */
export function withFileTab<T extends { key: string }>(tabs: T[], tab: T, now: (t: T) => string = (t) => t.key): { tabs?: T[]; activeTab: string } {
  const open = tabs.find((t) => sameLegacyFile(now(t), tab.key));
  if (open) return { activeTab: open.key };
  const key = freeKey(tabs, tab.key);
  return { tabs: [...tabs, { ...tab, key }], activeTab: key };
}

/** The client, file and view a tab's key names; null for another key. */
export function parseLegacyFileKey(key: string): { archiveId: number; at: TextAt; hex: boolean } | null {
  const m = /^legacy:(\d+):(hex|text):(?:e(\d+)(?:\|\d+)?|r:(.+)|s:(.+))$/.exec(key);
  if (!m) return null;
  const at: TextAt = m[3] !== undefined ? { entry: Number(m[3]) } : m[4] !== undefined ? { root: m[4] } : { server: m[5]! };
  return { archiveId: Number(m[1]), at, hex: m[2] === "hex" };
}

/** Bytes in a row of the hex view, and in a page read at once. */
export const ROW_BYTES = 16;
export const PAGE_BYTES = 64 * 1024;

/** The hex digits an offset of a file of `size` bytes takes: at least eight. */
export const offsetDigits = (size: number): number => Math.max(8, Math.max(0, size - 1).toString(16).length);

/** The bytes of a page, given as hex digits. */
export function bytesOf(hex: string): Uint8Array {
  const out = new Uint8Array(hex.length >> 1);
  for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  return out;
}

/** One row of the hex view: its offset, its bytes in hex (a gap after the eighth), and as characters, `.` for a byte
 *  that is not printable ASCII. */
export function hexRow(offset: number, bytes: Uint8Array, digits: number): { offset: string; hex: string; text: string } {
  const pairs = Array.from(bytes, (b) => b.toString(16).toUpperCase().padStart(2, "0"));
  const hex = [pairs.slice(0, 8).join(" "), pairs.slice(8).join(" ")].filter(Boolean).join("  ");
  const text = Array.from(bytes, (b) => (b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : ".")).join("");
  return { offset: offset.toString(16).toUpperCase().padStart(digits, "0"), hex, text };
}
