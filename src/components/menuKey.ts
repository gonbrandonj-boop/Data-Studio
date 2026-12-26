// The keys that reach the studio's menus from anywhere, as in every desktop program: F10, or Alt pressed and let go by
// itself. Pure: no React, no store. The menu bar (MenuBar.tsx) feeds it each key and opens when it says so.

export interface MenuKeyEvent {
  type: string;
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  metaKey: boolean;
  repeat: boolean;
  isComposing: boolean;
}

/** After a key went down or up. `alone`: Alt is down and nothing else has happened since (the caller also drops it
 *  when the pointer is pressed, the wheel turns or the window loses the keyboard, so Alt with a drag opens nothing).
 *  `open`: the menus are asked for now. AltGr is not Alt: it comes as another key, with Ctrl. */
export function menuKey(alone: boolean, e: MenuKeyEvent): { alone: boolean; open: boolean } {
  if (e.isComposing) return { alone: false, open: false };
  const plain = !e.ctrlKey && !e.shiftKey && !e.metaKey;
  if (e.type === "keydown") {
    if (e.key === "Alt") return { alone: e.repeat ? alone : plain, open: false };
    return { alone: false, open: e.key === "F10" && plain && !e.altKey && !e.repeat };
  }
  if (e.type === "keyup" && e.key === "Alt") return { alone: false, open: alone && plain };
  return { alone, open: false };
}
