// The exact format of an old client's file, named by the reader that opens it, as the
// editors open it (a copy staged in the change list first): shown first in the Inspector's Format, and beside each file
// of the "Client folder".

import { invoke } from "@tauri-apps/api/core";
import type { SupportLevel } from "../api";
import type { TextAt } from "./textApi";

export interface Exact {
  name: string;
  /** How far this exact form is supported; null keeps the kind's general level. */
  support: SupportLevel | null;
  /** Why it is read only or not recognised. */
  why: string | null;
  /** data.saf's form, when `name` is of the copy staged in the change list (what the next save writes). */
  saf: string | null;
}

/** The exact format of the file `at` of the client open as `id`; null for a kind no reader names. */
export const exactFormat = (id: number, at: TextAt) => invoke<Exact | null>("legacy_exact_format", { id, at });
