// Undo and Redo in a table's head. Seen in the real window on 2026-12-25: a press on Undo left the keyboard on
// nothing, because the button was switched off with `disabled` while its own step ran (and after the last step).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

test("Undo and Redo keep the keyboard when they go off: off is said, not made with `disabled`", () => {
  const head = readFileSync("src/features/table/FileHeader.tsx", "utf8");
  assert.match(head, /<IconButton icon=\{Undo2\} label=\{info\.state\.undoWhy \?\? stepWords\("Undo", info\.state\.undoGroup\)\} aria-disabled=\{!info\.state\.canUndo \|\| busy \|\| undefined\} className=\{HELD\} onClick=\{\(\) => void \(info\.state\.canUndo && !busy && p\.undo\(\)\)\} \/>/);
  assert.match(head, /<IconButton icon=\{Redo2\} label=\{stepWords\("Redo", info\.state\.redoGroup\)\} aria-disabled=\{!info\.state\.canRedo \|\| busy \|\| undefined\} className=\{HELD\} onClick=\{\(\) => void \(info\.state\.canRedo && !busy && p\.redo\(\)\)\} \/>/);
  assert.doesNotMatch(head, /icon=\{(Undo2|Redo2)\}[^\n]*\sdisabled=/);
  // Off, it looks as an icon button that is off does.
  assert.match(head, /const HELD = "aria-disabled:cursor-not-allowed aria-disabled:text-text-3 aria-disabled:hover:bg-transparent aria-disabled:\[&>svg\]:opacity-45";/);
  assert.match(readFileSync("src/components/ui/primitives.tsx", "utf8"), /disabled:cursor-not-allowed disabled:text-text-3 disabled:hover:bg-transparent disabled:\[&>svg\]:opacity-45/);
});
