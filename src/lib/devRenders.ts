// How often a panel was drawn again, counted in the development build only: the way to see that a panel is not drawn
// again for something that is not its own (the pointer moving over a map's picture). The release build counts nothing.

const counts: Record<string, number> = {};

/** One more drawing of the panel `name`. Called at the top of the panel's component. */
export function countRender(name: string): void {
  if (!import.meta.env.DEV) return;
  counts[name] = (counts[name] ?? 0) + 1;
  (globalThis as { __renders?: Record<string, number> }).__renders = counts;
}
