// The studio's own keys, as F1 lists them outside a table: every command that has a key, under its menu, and the few
// keys that are no command. Pure: no React, no store. A table lists its own keys on F1 (features/table/shortcuts.ts).
import type { ShortcutKey } from "./railRules.ts";

export interface KeyLine {
  keys: string;
  does: string;
}

export interface KeyGroup {
  group: string;
  items: KeyLine[];
}

/** Keys that are no command of the list; each is handled where its line says. */
export const OTHER_KEYS: readonly KeyLine[] = [
  // App.tsx `useAreaKeys`
  { keys: "Ctrl+1 to Ctrl+4", does: "Give an area the keys, in the order the areas stand on screen" },
  // components/TabWalk.tsx
  { keys: "Ctrl+Shift+Tab", does: "Walk the tabs by last use, the other way" },
  // components/MenuBar.tsx, menuKey.ts
  { keys: "F10, or Alt by itself", does: "Open the menus, or close them; the arrow keys move in them" },
  { keys: "Escape", does: "Close the window, menu or list in front; in a cell, drop what was typed" },
];

/** The list F1 shows: the commands that have a key, under their menus in the menus' order, then the other keys. */
export function studioKeys(commands: readonly { label: string; keys?: string; menu: string }[], menus: readonly string[]): KeyGroup[] {
  const groups: KeyGroup[] = menus
    .map((menu) => ({ group: menu, items: commands.filter((c) => c.menu === menu && c.keys).map((c) => ({ keys: c.keys!, does: c.label })) }))
    .filter((g) => g.items.length > 0);
  return [...groups, { group: "Everywhere", items: [...OTHER_KEYS] }];
}

/** The groups with only the lines every word of `query` is in (the group's name, the keys, or what they do). */
export function keysFound(groups: readonly KeyGroup[], query: string): KeyGroup[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return groups
    .map((g) => ({ ...g, items: g.items.filter((s) => words.every((w) => `${g.group} ${s.keys} ${s.does}`.toLowerCase().includes(w))) }))
    .filter((g) => g.items.length > 0);
}

/** F1 by itself, once a press. */
export const isKeysKey = (e: ShortcutKey): boolean => e.key === "F1" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && !e.isComposing && !e.repeat;
