// The text editor's and the hex view's rules: which files open as text and in which
// highlighting, a file's place in words, and the rows of a hex view. Pure: no React, no Tauri.
import type { TextAt } from "../../lib/legacy/textApi.ts";
import { freeKey } from "./tabKeys.ts";

/** The extensions opened as text, as the backend has them (`config::legacy_text::TEXT_EXTENSIONS`). */
const TEXT_EXTENSIONS = ["txt", "ini", "cfg", "xml", "fx", "lua"];

/** The extension of the last part of `name` (`\` or `/`), lower case; "" when it has none. */
function extensionOf(name: string): string {
  const file = name.split(/[\\/]/).pop() ?? name;
  const dot = file.lastIndexOf(".");
  return dot > 0 ? file.slice(dot + 1).toLowerCase() : "";
}

/** Whether the file `name` opens as text. */
export const isTextName = (name: string): boolean => TEXT_EXTENSIONS.includes(extensionOf(name));

/** The editor's highlighting for `name`: settings files as ini, XML as XML, the rest as plain text. */
export function textLanguage(name: string): "ini" | "xml" | "text" {
  const ext = extensionOf(name);
  return ext === "ini" || ext === "cfg" ? "ini" : ext === "xml" ? "xml" : "text";
}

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
