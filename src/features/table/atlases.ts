// The icon atlas images an editor shows: one fetch per atlas file (and fallback) until cleared. Pure (type imports only), so Node tests it; IconSprite gives it the command and the object URLs.
import type { IconCell } from "../../lib/api";

/** One atlas: its image's URL once loaded, or why it failed (naming the atlas); the sprites waiting on it. */
export interface Atlas { url?: string; error?: string; done: boolean; on: Set<() => void> }

interface AtlasIo {
  load(file: string, fallback: string | null): Promise<ArrayBuffer>;
  url(png: ArrayBuffer): string;
  revoke(url: string): void;
}

interface AtlasCache {
  get(c: IconCell): Atlas;
  /** Forgets every atlas (revoking its URL): the next sprite fetches again. A fetch still running is dropped. */
  clear(): void;
  /** Forgets the failed atlases and wakes their sprites, which fetch again (more archives open, a setting changed). */
  retryFailed(): void;
  /** True once after each `clear` or `rearm`: the editor tells the first failure, never one per row. */
  reportOnce(): boolean;
  /** A new editor on the same atlases: its first failure is told again. */
  rearm(): void;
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
          (png) => end(atlases.get(key) === made ? { url: io.url(png) } : {}),
          // Named by its atlas: one missing atlas must not read as if every icon failed.
          (e: unknown) => end({ error: `Icon atlas interface\\icon\\${c.file}: ${reason(e)}` }),
        );
      }
      return a;
    },
    clear() {
      atlases.forEach((a) => a.url && io.revoke(a.url));
      atlases.clear();
      reported = false;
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
