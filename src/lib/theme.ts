export type Theme = "light" | "dark";

const KEY = "studio.theme";

/** Dark unless the user chose light; storage that is missing or throws also means dark. */
export function readTheme(store: Pick<Storage, "getItem">): Theme {
  try {
    return store.getItem(KEY) === "light" ? "light" : "dark";
  } catch {
    return "dark";
  }
}

/** The `light` class on `<html>` (none for dark), then the choice is saved; a blocked store still leaves the theme set. */
export function applyTheme(t: Theme): void {
  document.documentElement.classList.toggle("light", t === "light");
  try {
    localStorage.setItem(KEY, t);
  } catch {
    // The look is applied for this run; the choice just does not survive a restart.
  }
}

/** The saved theme, read without letting a blocked `localStorage` throw. */
export function savedTheme(): Theme {
  try {
    return readTheme(localStorage);
  } catch {
    return "dark";
  }
}
