// What closing would lose, in words. Pure.

/** What closing would discard, as a sentence, or null when nothing would be lost. */
export function losses(dirtyTables: number, pendingAssets = 0): string | null {
  const parts: string[] = [];
  if (dirtyTables > 0) parts.push(`${dirtyTables} table${dirtyTables === 1 ? " has" : "s have"} edits that are not saved`);
  if (pendingAssets > 0) parts.push(`${pendingAssets} editor${pendingAssets === 1 ? " holds" : "s hold"} work that is not saved or staged`);
  return parts.length ? `${parts.join("; ")}. Closing discards them; save first to keep them.` : null;
}
