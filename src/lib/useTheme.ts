import { useSyncExternalStore } from "react";
import { applyTheme, type Theme } from "./theme.ts";

const listeners = new Set<() => void>();
const current = (): Theme => (document.documentElement.classList.contains("light") ? "light" : "dark");
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => void listeners.delete(fn);
};
const set = (t: Theme) => {
  applyTheme(t);
  listeners.forEach((fn) => fn());
};

/** Applies and saves the theme from outside a component (a command); every user of the hook follows. */
export const toggleTheme = (): void => set(current() === "light" ? "dark" : "light");

/** The theme on `<html>` and a setter that applies and saves it; every user of the hook follows a change. */
export function useTheme(): [Theme, (t: Theme) => void] {
  return [useSyncExternalStore(subscribe, current), set];
}
