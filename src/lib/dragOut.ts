// Files dragged out of a list into Explorer, or copied: what a list's rows need. The rest (features/dragOut) loads apart.
import type { KeyboardEvent, MouseEvent, PointerEvent } from "react";
import { invoke } from "@tauri-apps/api/core";

/** Files being written to the temporary folder, to be dragged from there. */
export interface Preparing {
  run: number;
  jobId: number;
  files: number;
  bytes: number;
}

/** Starts writing the files that were chosen. */
export type Prepare = () => Promise<Preparing>;

/** The entries `files`, and an old client's `folders` with all they hold, of the open archive `id`. */
export const prepareEntries = (id: number, files: number[], folders: number[] = []): Promise<Preparing> => invoke<Preparing>("drag_out_prepare", { id, files, folders });

const load = () => import("../features/dragOut/DragOut");

/** A row's handlers: a drag takes it out of the window, a right click offers Copy files. `take` selects the row when it
 *  is not selected, and gives what is. */
export const dragRow = (take: () => Prepare) => ({
  onPointerDown: (e: PointerEvent) => {
    if (e.button !== 0 || e.pointerType === "touch") return;
    const { pointerId, clientX, clientY } = e;
    // Most presses are clicks: code that does not load is not told here, but by Copy files.
    void load().then((m) => m.out.press({ pointerId, clientX, clientY }, take), () => undefined);
  },
  onContextMenu: (e: MouseEvent) => {
    e.preventDefault();
    const { clientX: x, clientY: y } = e;
    const prepare = take();
    void load().then((m) => m.useCopyMenu.setState({ x, y, prepare }, true));
  },
});

/** Ctrl+C on the list itself, with no text selected, copies the files; whether it was that. */
export function copyKey(e: KeyboardEvent, prepare: Prepare | null): boolean {
  if (!prepare || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || e.key.toLowerCase() !== "c") return false;
  if (e.target !== e.currentTarget || window.getSelection()?.toString()) return false;
  e.preventDefault();
  void load().then((m) => m.out.copy(prepare));
  return true;
}

/** Whether these are files the studio itself is dragging: its own window does not take them. */
export const isOwnDrag = (paths: string[]): boolean => paths.length > 0 && paths.every((p) => /[\\/]drag-out[\\/]\d+[\\/]files[\\/]/i.test(p));
