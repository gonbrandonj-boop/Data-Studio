// What an old client's tab was showing, kept while the studio runs, also across a project's opening: a tab that is
// not shown is unmounted, and is shown again where it was left.

export const held = new Map<string, unknown>();

/** True when `value` is not what `key` last held, and holds it: an effect's reset to the top runs for a new folder or
 * index, not again when a hidden tab is shown. */
export function changed(key: string, value: string): boolean {
  const was = held.get(key);
  held.set(key, value);
  return was !== value;
}
