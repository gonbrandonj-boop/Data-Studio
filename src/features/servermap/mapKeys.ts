// What a server map's 3D page takes from the keyboard and the mouse that no command of lib/keyBindings.ts owns, so the
// user cannot change it (tools/useMapTools.ts, useGizmo.ts, useDrag.ts, legacy/useMove3D.ts, gameview/flyCamera.ts).
// Help shows it under the keys that can be changed (MapKeysDialog.tsx), with the studio's own keys (RESERVED there).

export const FIXED_KEYS: readonly (readonly [keys: string, does: string])[] = [
  ["Escape", "Lets go of what is chosen, or stops the drawing or the drag"],
  ["Shift held", "A step key steps by ten"],
  ["Ctrl held", "Snaps a move to whole steps and a turn to 15 degrees, as the Snap switch does"],
  ["Right button held", "Looks around; the fly keys fly, and the wheel sets the speed"],
  ["Middle button held", "Slides the view"],
];
