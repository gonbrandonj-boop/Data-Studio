// What of each open client's change list touches its icon folder, by archive id. The change list's own module tells it
// (lib/legacy/editApi.ts, which loads with a client's view, not at startup); the table's icons read it, and are read
// from the client again when theirs differs.
import { create } from "zustand";

export const useIconChanges = create<Record<number, string>>(() => ({}));
