// Whose answer the inspector shows: a click asks the backend, and an older click's answer can come last.

let turn = 0;

/** Starts a turn. What it returns says whether it is still the last one started. */
export function newTurn(): () => boolean {
  const mine = ++turn;
  return () => mine === turn;
}
