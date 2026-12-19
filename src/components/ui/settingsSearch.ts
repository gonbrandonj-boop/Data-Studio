/** Whether every word of `query` appears (any case) in the words a setting offers: its group's name,
 *  its label and its hint. A blank query matches everything. */
export function settingMatches(query: string, ...words: (string | null | undefined)[]): boolean {
  const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (terms.length === 0) return true;
  const text = words.filter(Boolean).join(" ").toLowerCase();
  return terms.every((t) => text.includes(t));
}
