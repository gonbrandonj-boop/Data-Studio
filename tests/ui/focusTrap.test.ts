import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { inFront, nextInTrap, TABBABLE } from "../../src/components/ui/focusTrap.ts";

const src = (p: string) => readFileSync(new URL(`../../src/${p}`, import.meta.url), "utf8");

test("Tab goes round a window's own controls and never out of it", () => {
  assert.equal(nextInTrap(3, 2, false), 0, "from the last, forward, to the first");
  assert.equal(nextInTrap(3, 0, true), 2, "from the first, back, to the last");
  assert.equal(nextInTrap(3, 1, false), 2);
  assert.equal(nextInTrap(3, 1, true), 0);
  assert.equal(nextInTrap(3, -1, false), 0, "the keyboard was outside: forward lands on the first");
  assert.equal(nextInTrap(3, -1, true), 2, "the keyboard was outside: back lands on the last");
  assert.equal(nextInTrap(3, 9, false), 0, "a place that is no longer there counts as outside");
  assert.equal(nextInTrap(1, 0, false), 0, "one control keeps the keyboard");
  assert.equal(nextInTrap(0, -1, false), undefined, "nothing to land on: the window itself keeps it");
});

test("a key belongs to the window in front only, so Escape closes one window at a time", () => {
  assert.equal(inFront(["a", "b"], "b"), true);
  assert.equal(inFront(["a", "b"], "a"), false, "the window under another one hears nothing");
  assert.equal(inFront([], "a"), false);
});

test("what is off or taken out of the order is not a stop", () => {
  for (const no of ["button:not([disabled])", "input:not([disabled])", '[tabindex]:not([tabindex="-1"])', ':not([type="hidden"])']) assert.ok(TABBABLE.includes(no), no);
});

test("the shared window traps the keyboard, and listens for Escape nowhere else", () => {
  const modal = src("components/Modal.tsx");
  assert.match(modal, /useFocusTrap\(box, onClose\);/);
  assert.match(modal, /<div ref=\{box\} tabIndex=\{-1\} role="dialog" aria-modal="true"/);
  assert.ok(!/addEventListener\("keydown"/.test(modal), "one listener for Escape and Tab, in the trap");
  const trap = src("components/ui/focusTrap.ts");
  assert.match(trap, /if \(before\?\.isConnected\) before\.focus\(/, "the control that opened it has the keyboard again");
  assert.match(trap, /if \(!el\.contains\(document\.activeElement\)\) own\.focus\(/, "a window that focused a control of its own keeps that");
  // Found in review 2026-12-24: read in the effect, the way back was the window's own box whenever it had `autoFocus`.
  assert.match(trap, /const \[from\] = useState\(\(\) => \(document\.activeElement instanceof HTMLElement \? document\.activeElement : null\)\);/, "where the keyboard was is read as the window is first drawn");
  // Found 2026-12-25 (the tracing of "History did not open"): a window drawn in the place of a loading one read the
  // loading window as the way back, which is gone by then, and closed onto nothing.
  assert.match(trap, /const before = from\?\.isConnected && !el\.contains\(from\) \? from : document\.activeElement instanceof HTMLElement && document\.activeElement !== document\.body && !el\.contains\(document\.activeElement\) \? document\.activeElement : null;/);
  assert.match(trap, /inside\.current = document\.activeElement instanceof HTMLElement && el\.contains\(document\.activeElement\) \? document\.activeElement : null;/, "an effect run twice in development leaves the keyboard on the window's own control");
});
