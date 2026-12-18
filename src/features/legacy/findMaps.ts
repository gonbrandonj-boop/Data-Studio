// Find a map on the Maps page: pure, so the UI tests read it.

/** The maps that `text` names: by the start of the number, with or without "Map" before it, or by a part of the name. */
export function findMaps<T extends { number: number; name: string | null }>(maps: T[], text: string): T[] {
  const wanted = text.trim().toLowerCase();
  const number = wanted.replace(/^map\s*/, "");
  return maps.filter((m) => String(m.number).startsWith(number) || !!m.name?.toLowerCase().includes(wanted));
}
