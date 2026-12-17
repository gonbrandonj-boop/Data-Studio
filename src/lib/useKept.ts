// A tab that is not shown is unmounted: what its list was filtered and sorted by, and where it was scrolled to, is kept
// here until the studio closes.

import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useApp } from "../stores/app";
import { held } from "./held";

const kept = new Map<string, unknown>();

/** `useState` whose value is still there when the list `key` of this project is shown again. */
export function useKept<T>(key: string, initial: T) {
  const project = useApp((s) => s.project?.dir);
  const id = `${project}|${key}`;
  const state = useState<T>(() => (kept.has(id) ? (kept.get(id) as T) : initial));
  const [value] = state;
  useEffect(() => void kept.set(id, value), [id, value]);
  return state;
}

/** `useState` kept by `key` alone, also across a project's opening: an old client's tab. */
export function useHeld<T>(key: string, initial: T) {
  const state = useState<T>(() => (held.has(key) ? (held.get(key) as T) : initial));
  const [value] = state;
  useEffect(() => void held.set(key, value), [key, value]);
  return state;
}

/** Keeps a list's scroll position; put back once its rows are there (`ready`). `use` is where it is kept. */
export function useKeptScroll(key: string, ref: RefObject<HTMLElement | null>, ready: boolean, use: typeof useKept = useKept) {
  const [top, setTop] = use(`${key}:top`, 0);
  const back = useRef(top);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || !ready) return;
    if (back.current && el.scrollTop === 0) el.scrollTop = back.current; // unless the user scrolled while the rows loaded
    back.current = 0;
    setTop(el.scrollTop); // a new filter moved it while nobody listened
    let t = 0;
    const save = () => {
      clearTimeout(t);
      t = window.setTimeout(() => setTop(el.scrollTop), 100);
    };
    el.addEventListener("scroll", save, { passive: true });
    return () => {
      clearTimeout(t);
      el.removeEventListener("scroll", save);
    };
  }, [ref, ready, setTop]);
}
