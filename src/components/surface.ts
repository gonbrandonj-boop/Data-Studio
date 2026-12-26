// The editing surface at its largest (docs/REDESIGN.md, C7): the sidebar, the status line and Details step aside and
// the document in front takes their room. F11, the View menu, a double click on a tab or the button in the title line
// put it on and take it off; nothing is closed and nothing is unloaded, so what was open is there when it comes back.
import { create } from "zustand";

export const useSurface = create<{ max: boolean }>(() => ({ max: false }));

export const toggleSurface = (): void => useSurface.setState((s) => ({ max: !s.max }));

/** F11 alone, not held down: the key that toggles the surface. */
export const isSurfaceKey = (e: { key: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean; repeat: boolean }): boolean =>
  e.key === "F11" && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && !e.repeat;
