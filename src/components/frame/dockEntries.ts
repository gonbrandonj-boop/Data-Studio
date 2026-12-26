// The bottom bar's entries that are commands (DockCommands.tsx): which commands, under which short names, in the
// order Direction D v31's dock has them. Pure.

export const DOCK_COMMANDS = [
  { id: "view.references", label: "References", title: "References: what the selected row names, in Details" },
  { id: "table.history", label: "History", title: "History: the named snapshots of the table in front" },
  { id: "review.changes", label: "Changes", title: "Changes: review what is changed since the last save" },
  { id: "view.problems", label: "Problems", title: "Problems: what the checks found in the table in front, in Details" },
] as const;

export type DockCommandId = (typeof DOCK_COMMANDS)[number]["id"];
