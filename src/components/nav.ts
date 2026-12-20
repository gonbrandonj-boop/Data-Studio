// The sidebar's entries, in their order. Pure: Shell.tsx gives each its icon.
import type { ScreenKind } from "../stores/app";

/** `dialog`: a dialog the sidebar opens over the current screen. */
export type NavItem = { id: string; label: string; needsProject?: true } & ({ kind: ScreenKind } | { dialog: "keys" });
type NavGroup = { title: string | null; items: NavItem[] };

export const NAV: NavGroup[] = [
  { title: null, items: [{ id: "home", label: "Home", kind: "dashboard" }] },
  {
    title: "Studio",
    items: [
      // Opens with or without a project: the owner opens archives and folders and keeps no projects.
      { id: "settings", label: "Settings", kind: "settings" },
      { id: "keys", label: "Keys", dialog: "keys" },
    ],
  },
];
