// A table's Undo or Redo that another half takes with it: a gesture of a server map's 3D page on its client's map too
// (servermap/tools/gestureLog.ts). Given the verb, the function that takes the whole step, or null when the next step
// is the table's own.
export const stepLinks = new Map<number, (verb: "Undo" | "Redo") => (() => Promise<boolean>) | null>();
