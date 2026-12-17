// .sah and .patch opened by a double click, opt-in, and the file the studio was started with.

import { invoke } from "@tauri-apps/api/core";

/** The setting as it now is, and what Windows does with each kind, in words. */
export interface Associated {
  on: boolean;
  words: string[];
}

export const associateApi = {
  /** What Windows has now: on when both kinds open in this copy of the studio (off by default). */
  get: () => invoke<Associated>("legacy_associate_get"),
  /** Turns it on or off; refused, it stays as it was. */
  set: (on: boolean) => invoke<Associated>("legacy_associate_set", { on }),
  /** The .sah or .patch the studio was started with, once; null after that or without one. */
  launched: () => invoke<string | null>("legacy_launched"),
};
