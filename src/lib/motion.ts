// Less motion, as the studio's own choice beside Windows' one: with either, nothing slides, fades or turns by itself
// (styles/index.css), and a 3D preview stands still until it is turned by hand.

export type Motion = "system" | "less";

const KEY = "studio.motion";
/** On `<html>` while the studio's own choice is "less". */
export const LESS_MOTION = "less-motion";

/** What Windows asks unless the user chose less here; storage that is missing or throws also means that. */
export function readMotion(store: Pick<Storage, "getItem">): Motion {
  try {
    return store.getItem(KEY) === "less" ? "less" : "system";
  } catch {
    return "system";
  }
}

/** The class on `<html>`, then the choice is saved; a blocked store still leaves it set for this run. */
export function applyMotion(m: Motion): void {
  document.documentElement.classList.toggle(LESS_MOTION, m === "less");
  try {
    localStorage.setItem(KEY, m);
  } catch {
    // Applied for this run; the choice just does not survive a restart.
  }
}

/** The saved choice, read without letting a blocked `localStorage` throw. */
export function savedMotion(): Motion {
  try {
    return readMotion(localStorage);
  } catch {
    return "system";
  }
}

/** Whether motion is to be left out now: the studio's own choice, or Windows'. */
export const lessMotion = (): boolean =>
  document.documentElement.classList.contains(LESS_MOTION) || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
