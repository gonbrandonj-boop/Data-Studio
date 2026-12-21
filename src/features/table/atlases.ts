// The icon atlas images an editor shows: one fetch per atlas file (and fallback) until cleared. Pure (type imports only), so Node tests it; IconSprite gives it the command and the object URLs.
import type { IconCell } from "../../lib/api";

/** One atlas: its image's URL once loaded, or why it failed (naming the atlas); the sprites waiting on it. */
/** `size`: the sheet's width and height in pixels, once it is read. */
export interface Atlas { url?: string; size?: [number, number]; error?: string; done: boolean; on: Set<() => void> }

interface AtlasIo {
  load(file: string, fallback: string | null): Promise<ArrayBuffer>;
  url(png: ArrayBuffer): string;
  revoke(url: string): void;
}

interface AtlasCache {
  get(c: IconCell): Atlas;
  /** Forgets every atlas (revoking its URL) and wakes the sprites that show one, which fetch again. A fetch still
   *  running is dropped. */
  clear(): void;
  /** Forgets the failed atlases and wakes their sprites, which fetch again (more archives open, a setting changed). */
  retryFailed(): void;
  /** True once after each `clear` or `rearm`: the editor tells the first failure, never one per row. */
  reportOnce(): boolean;
  /** A new editor on the same atlases: its first failure is told again. */
  rearm(): void;
}

/** The changes of a client's list that touch a file of its icon folder, as one text: while it stays, so do the icons. */
export const iconChanges = (rows: readonly { id: number; text: string }[] | undefined): string =>
  (rows ?? []).filter((r) => /interface\\icon\\/i.test(r.text)).map((r) => r.id).join();

/** A PNG's width and height, from its header; nothing when the bytes are no PNG. */
export function pngSize(png: ArrayBuffer): [number, number] | undefined {
  if (png.byteLength < 24) return undefined;
  const v = new DataView(png);
  if (v.getUint32(0) !== 0x89504e47 || v.getUint32(12) !== 0x49484452) return undefined;
  return [v.getUint32(16), v.getUint32(20)];
}

/** Why a fetch failed: a refused command's message (`{ code, message }`, as Tauri rejects), an Error's, or the text. */
const reason = (e: unknown): string => {
  const m = typeof e === "object" && e !== null && "message" in e ? e.message : e;
  return m === undefined || m === null || m === "" ? "no reason was given" : String(m);
};

export function atlasCache(io: AtlasIo): AtlasCache {
  const atlases = new Map<string, Atlas>();
  let reported = false;
  return {
    get(c) {
      const key = `${c.file}|${c.fallback ?? ""}`;
      let a = atlases.get(key);
      if (!a) {
        const made: Atlas = { done: false, on: new Set() };
        atlases.set(key, (a = made));
        const end = (set: Partial<Atlas>) => {
          Object.assign(made, set, { done: true });
          made.on.forEach((f) => f());
        };
        io.load(c.file, c.fallback).then(
          (png) => end(atlases.get(key) === made ? { url: io.url(png), size: pngSize(png) } : {}),
          // Named by its atlas: one missing atlas must not read as if every icon failed.
          (e: unknown) => end({ error: `Icon atlas interface\\icon\\${c.file}: ${reason(e)}` }),
        );
      }
      return a;
    },
    clear() {
      const shown = [...atlases.values()];
      atlases.clear();
      reported = false;
      // A sprite drawn from an atlas asks again before its picture's URL goes: it never shows a picture that is gone.
      shown.forEach((a) => a.on.forEach((f) => f()));
      shown.forEach((a) => a.url && io.revoke(a.url));
    },
    retryFailed() {
      atlases.forEach((a, key) => {
        if (a.error === undefined) return;
        atlases.delete(key);
        a.on.forEach((f) => f());
      });
    },
    rearm() {
      reported = false;
    },
    reportOnce() {
      const first = !reported;
      reported = true;
      return first;
    },
  };
}
