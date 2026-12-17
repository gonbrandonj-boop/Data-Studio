// What an open client table's marks (DbMarks) share with the windows on the old server's database: the connection the
// Database window compares with, and how often anything was saved into a database, so the marks are read again, and
// how often they changed, so an open form asks for its row again.
import { create } from "zustand";
import type { Connection } from "./setupApi";

/** `pick`: by the client's archive id; none picked: its first open connection. */
export const useDbChoice = create<{ pick: Record<number, Connection>; saved: number; marked: number }>(() => ({ pick: {}, saved: 0, marked: 0 }));

export const pickConnection = (archiveId: number, c: Connection): void => useDbChoice.setState((s) => ({ pick: { ...s.pick, [archiveId]: c } }));
/** A database was written, or connected again: what was read from it is old. */
export const readAgain = (): void => useDbChoice.setState((s) => ({ saved: s.saved + 1 }));
