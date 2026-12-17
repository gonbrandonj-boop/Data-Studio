// The virtualizer's indexes plus every kept index (editing/active) that exists and is not already shown, once each.
export function withKept(shown: number[], keep: (number | undefined)[], count: number): number[] {
  const extra = [...new Set(keep)].filter((i): i is number => i !== undefined && i >= 0 && i < count && !shown.includes(i));
  return extra.length ? [...shown, ...extra].sort((a, b) => a - b) : shown;
}
