// An old client's file opened outside the studio from a copy in Windows' temporary folder, and a
// changed copy offered back as one Replace in the client's change list.

import { invoke } from "@tauri-apps/api/core";
import type { ClientChanges } from "./editApi";

/** Windows' own program for the file's kind (text, pictures and sounds only), or Open with. */
export type OutsideHow = "own" | "openWith";

/** A copy whose bytes changed since it was made, or last offered. */
export interface OutsideOffer {
  n: number;
  archiveId: number;
  /** The file as the tree shows it (`Data\…`). */
  name: string;
  /** The copy. */
  file: string;
  size: number;
  /** The bytes offered: only those are staged. */
  sha256: string;
}

/** A changed copy whose client is not open now: offered once it is. */
export interface OutsideWaiting {
  name: string;
  file: string;
  /** The client's folder. */
  client: string;
}

export const outsideApi = {
  open: (id: number, seen: string, entry: number, how: OutsideHow) => invoke<string>("legacy_outside_open", { id, seen, entry, how }),
  /** `fresh`: the page's first look (a start, a reload), which asks again about every changed copy. */
  offers: (fresh: boolean) => invoke<{ offers: OutsideOffer[]; waiting: OutsideWaiting[] }>("legacy_outside_offers", { fresh }),
  take: (n: number, sha256: string) => invoke<ClientChanges>("legacy_outside_take", { n, sha256 }),
  /** `again`: another question took the offer's place, so it is asked again at the next focus. */
  decline: (n: number, sha256: string, again: boolean) => invoke<void>("legacy_outside_decline", { n, sha256, again }),
};
