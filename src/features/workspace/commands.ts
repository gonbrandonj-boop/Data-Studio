// A command of the workspace's menus and of its search: the page's own function, with its name, its keys and why it
// cannot be run now.

export interface Command {
  id: string;
  name: string;
  /** The keys that run it elsewhere, shown beside it. */
  keys?: string;
  run: () => void;
  /** A switch: whether it is on. */
  on?: boolean;
  /** Why it cannot be run now. */
  why?: string | null;
}
/** `null` in `items` is a line between groups. */
export interface Menu { name: string; items: (Command | null)[] }

/** Every command with its menu's name, for the search. */
export const commandsOf = (menus: readonly Menu[]) => menus.flatMap((m) => m.items.filter((c): c is Command => c !== null).map((c) => ({ ...c, menu: m.name })));
/** The commands whose menu and name hold every word typed, in the menus' order; all of them for no words. */
export function found<C extends { name: string; menu: string }>(all: readonly C[], typed: string): C[] {
  const words = typed.toLowerCase().split(/\s+/).filter(Boolean);
  return all.filter((c) => words.every((w) => `${c.menu} ${c.name}`.toLowerCase().includes(w)));
}

/** A dialog is open over the page: the workspace's own keys (the command search, the fullscreen viewport) wait. */
export const modalOpen = () => !!document.querySelector('[aria-modal="true"]');
