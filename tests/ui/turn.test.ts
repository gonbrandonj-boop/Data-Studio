import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { newTurn } from "../../src/lib/turn.ts";

test("an older click's answer is not the last turn's, whichever comes first", () => {
  const first = newTurn();
  assert.equal(first(), true);
  const second = newTurn();
  assert.deepEqual([first(), second()], [false, true]);
});

// B: a late answer put the entry clicked before over the one clicked last, and took the pick of an added row away.
test("every list that fills the inspector shows the last click's answer only, and a clear ends the turn", () => {
  const read = (file: string) => readFileSync(new URL(`../../src/${file}`, import.meta.url), "utf8");
  const answers = read("features/legacy/ClientTree.tsx").split("\n").filter((l) => /setInspector\(\{/.test(l));
  assert.equal(answers.length, 1);
  assert.match(answers[0]!, /if \(last\(\)\) setInspector\(/);
  assert.match(read("stores/app.ts"), /setInspector: \(inspector\) => \(newTurn\(\), set\(/);
});

// A value typed while "Choose a file" was open was replaced by what the file gave.
test("the window takes no key or click while a file or folder is chosen", () => {
  const dialogs = readFileSync(new URL("../../src-tauri/src/commands/system.rs", import.meta.url), "utf8").split("AsyncFileDialog::new()").slice(1);
  assert.equal(dialogs.length, 4);
  for (const d of dialogs) assert.match(d, /^\s*\.set_parent\(&window\)/);
});
