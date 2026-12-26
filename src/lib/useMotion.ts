import { useSyncExternalStore } from "react";
import { applyMotion, LESS_MOTION, type Motion } from "./motion.ts";

const listeners = new Set<() => void>();
const current = (): Motion => (document.documentElement.classList.contains(LESS_MOTION) ? "less" : "system");
const subscribe = (fn: () => void) => {
  listeners.add(fn);
  return () => void listeners.delete(fn);
};
const set = (m: Motion) => {
  applyMotion(m);
  listeners.forEach((fn) => fn());
};

/** The studio's own motion choice on `<html>` and a setter that applies and saves it; every user follows a change. */
export function useMotion(): [Motion, (m: Motion) => void] {
  return [useSyncExternalStore(subscribe, current), set];
}
