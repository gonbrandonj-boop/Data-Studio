// What asks for the window of one record's references: "what uses this", "what a change reaches", and the same
// record in the other open clients. The window (UsesLayer) takes the ask; nothing is opened from here.
import { create } from "zustand";
import type { LabelTarget } from "../../lib/api";

export type UsesMode = "uses" | "impact" | "compare";

export interface UsesAsk {
  archiveId: number;
  target: LabelTarget;
  key: number;
  /** The record in words, for the window's title. */
  name: string;
  mode: UsesMode;
}

export const useUsesAsk = create<{ asked: UsesAsk | null }>(() => ({ asked: null }));

export const askUses = (asked: UsesAsk): void => useUsesAsk.setState({ asked });

/** A file of an open old client that is asked about: what names it, and for a map what it names. */
export interface FileAsk { archiveId: number; entry: number; name: string; map: boolean }

export const useFileAsk = create<{ asked: FileAsk | null }>(() => ({ asked: null }));

/** The client's file `entry`, called `name`, as what is asked about. */
export const fileAskOf = (archiveId: number, entry: number, name: string): FileAsk => ({ archiveId, entry, name, map: /\.(wld|svmap)$/i.test(name) });

/** Asks what names the client's file `entry`, called `name`. */
export const askFileUses = (archiveId: number, entry: number, name: string): void => useFileAsk.setState({ asked: fileAskOf(archiveId, entry, name) });
