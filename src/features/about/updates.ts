// Check for updates: the list of releases, which one is newer, and its download. This file imports nothing.

/** The address of updates.json. While it is empty, the dialog
 *  says it is not set up and nothing is fetched. Setting it also needs its origin added to `connect-src` in `app.security.csp`
 *  of src-tauri/tauri.conf.json, or the app's webview
 *  refuses the request. */
export const UPDATES_URL: string = "https://d1n6dyqwf425eg.cloudfront.net/updates.json";

/** The largest list read, in bytes, and the largest release file. */
export const MANIFEST_MAX = 1_000_000;
export const SIZE_MAX = 150_000_000;
const NOTES_MAX = 100;
const NOTE_MAX = 1000;
const SECTIONS_MAX = 50;
const ITEMS_MAX = 200;
/** How long the server has to answer with the whole list. The download has no such limit. */
const CHECK_MS = 15000;

/** One part of a release's full changelog. An item may start with a `**short name**`. */
interface ChangeSection {
  title: string;
  items: string[];
}

/** One release in updates.json; `file` is its zip, relative to the list. `notes` are the highlights, all that 0.1.0 reads;
 *  `changes` is the full changelog, where a release has one. */
export interface Release {
  version: string;
  date: string;
  notes: string[];
  file: string;
  size: number;
  sha256: string;
  changes?: ChangeSection[];
}

const VERSION = /^(0|[1-9]\d{0,5})\.(0|[1-9]\d{0,5})\.(0|[1-9]\d{0,5})$/;
// Each part starts with a letter or digit: no "..", no leading "/", no scheme, no "\" and no "%".
const FILE = /^([A-Za-z0-9][A-Za-z0-9._-]*\/)*[A-Za-z0-9][A-Za-z0-9._-]*\.zip$/;

/** Above 0 when `a` is the newer of two x.y.z versions, below 0 when `b` is. */
export function compareVersions(a: string, b: string): number {
  const [x, y] = [a.split(".").map(Number), b.split(".").map(Number)];
  return x[0]! - y[0]! || x[1]! - y[1]! || x[2]! - y[2]!;
}

function isDate(text: unknown): boolean {
  if (typeof text !== "string" || !/^\d{4}-\d\d-\d\d$/.test(text)) return false;
  const at = new Date(`${text}T00:00:00Z`);
  return !Number.isNaN(at.getTime()) && at.toISOString().startsWith(text);
}

// Also no zero-width, line-separator or bidi character: a note could read as something else with them.
const isNote = (n: unknown) => typeof n === "string" && n.trim() !== "" && n.length <= NOTE_MAX && !/[\u0000-\u001f\u007f\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]/.test(n);

function isSection(value: unknown): boolean {
  const s = (value ?? {}) as ChangeSection;
  return isNote(s.title) && Array.isArray(s.items) && s.items.length > 0 && s.items.length <= ITEMS_MAX && s.items.every(isNote);
}

function releaseOf(value: unknown, index: number): Release {
  const r = (value ?? {}) as Release;
  const wrong =
    typeof r.version !== "string" || !VERSION.test(r.version) ? "version"
    : !isDate(r.date) ? "date"
    : !Array.isArray(r.notes) || r.notes.length === 0 || r.notes.length > NOTES_MAX || !r.notes.every(isNote) ? "notes"
    : typeof r.file !== "string" || !FILE.test(r.file) ? "file"
    : !Number.isSafeInteger(r.size) || r.size <= 0 || r.size > SIZE_MAX ? "size"
    : typeof r.sha256 !== "string" || !/^[0-9a-f]{64}$/.test(r.sha256) ? "sha256"
    : r.changes !== undefined && (!Array.isArray(r.changes) || r.changes.length === 0 || r.changes.length > SECTIONS_MAX || !r.changes.every(isSection)) ? "changes"
    : null;
  if (wrong) throw new Error(`The version list is not valid (release ${index + 1}: ${wrong})`);
  const changes = r.changes?.map(({ title, items }) => ({ title, items }));
  return { version: r.version, date: r.date, notes: r.notes, file: r.file, size: r.size, sha256: r.sha256, ...(changes && { changes }) };
}

/** updates.json's releases, newest version first. Throws on anything that is not as it should be, an empty list too. */
export function parseReleases(text: string): Release[] {
  let list: unknown;
  try {
    list = (JSON.parse(text) as { releases?: unknown } | null)?.releases;
  } catch {
    throw new Error("The version list is not valid (no JSON)");
  }
  if (!Array.isArray(list) || list.length === 0) throw new Error("The version list is not valid (no releases)");
  const releases = list.map(releaseOf).sort((a, b) => compareVersions(b.version, a.version));
  const twice = releases.find((r, i) => r.version === releases[i + 1]?.version);
  if (twice) throw new Error(`The version list is not valid (${twice.version} is in it twice)`);
  return releases;
}

/** The address of a release's file: on the list's own server, under the list's own folder. */
export function fileUrl(listUrl: string, file: string): string {
  const folder = new URL(".", listUrl).href;
  const url = new URL(file, folder).href;
  if (!FILE.test(file) || !url.startsWith(folder)) throw new Error("The release's file is outside the version list's folder");
  return url;
}

/** The body of a GET over https, following no redirect; throws `tooLong` as soon as it is over `max` bytes. */
async function getBlob(url: string, max: number, tooLong: string, signal: AbortSignal, get: typeof fetch): Promise<Blob> {
  if (!URL.canParse(url) || new URL(url).protocol !== "https:") throw new Error("The update address must be an https address");
  const plain = (e: unknown) => {
    if (e instanceof DOMException && e.name === "TimeoutError") return new Error(`The server did not answer within ${CHECK_MS / 1000} s`);
    return e instanceof TypeError ? new Error("The update server could not be reached, or the connection broke") : e;
  };
  try {
    const res = await get(url, { redirect: "error", cache: "no-store", signal });
    if (!res.ok) throw new Error(`The server answered ${res.status}`);
    const parts: Uint8Array<ArrayBuffer>[] = [];
    let length = 0;
    const reader = res.body?.getReader();
    for (let part = await reader?.read(); part && !part.done; part = await reader?.read()) {
      length += part.value.length;
      if (length > max) {
        void reader?.cancel().catch(() => {});
        throw new Error(tooLong);
      }
      parts.push(part.value);
    }
    return new Blob(parts, { type: "application/octet-stream" });
  } catch (e) {
    throw plain(e);
  }
}

/** Reads the list: its releases, newest first. */
export async function checkUpdates(url: string, get: typeof fetch = fetch): Promise<Release[]> {
  return parseReleases(await (await getBlob(url, MANIFEST_MAX, "The version list is too large", AbortSignal.timeout(CHECK_MS), get)).text());
}

/** Downloads a release's file and checks its size and SHA-256. `signal` is the only thing that stops it early. */
export async function downloadRelease(listUrl: string, release: Release, signal: AbortSignal, get: typeof fetch = fetch): Promise<Blob> {
  const blob = await getBlob(fileUrl(listUrl, release.file), release.size, "The file is larger than the version list says", signal, get);
  if (blob.size !== release.size) throw new Error("The file's size is not what the version list says");
  const hash = Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", await blob.arrayBuffer())), (b) => b.toString(16).padStart(2, "0")).join("");
  if (hash !== release.sha256) throw new Error("The file's checksum is not what the version list says");
  signal.throwIfAborted();
  return blob;
}

let atStart: Promise<string | null> | undefined;

/** The check at the app's start, once per run however often it is called: the newer version, told once, or null. A
 *  failure is only logged: the dialog checks again when it opens, and shows the reason. */
export function checkAtStart(url: string, installed: string, tell: (version: string) => void, get: typeof fetch = fetch): Promise<string | null> {
  return (atStart ??= (async () => {
    if (!url) return null;
    try {
      const newest = (await checkUpdates(url, get))[0]!.version;
      if (compareVersions(newest, installed) <= 0) return null;
      tell(newest);
      return newest;
    } catch (e) {
      console.warn("the check for updates failed", e);
      return null;
    }
  })());
}
