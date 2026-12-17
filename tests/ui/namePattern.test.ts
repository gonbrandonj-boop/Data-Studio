import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { itemTooltip } from "../../src/features/record/tooltip.ts";
import { example, START } from "../../src/features/table/namePattern.ts";

test("the pattern's example shows its spaces and every place of the name", () => {
  assert.equal(example(START), "A sharp blade.\n{c5}[Enhancement: Lapisia]{/c}");
  assert.equal(example(" [{name}]"), "A sharp blade. [Lapisia]");
  assert.equal(example("{name}{name}"), "A sharp blade.\nLapisiaLapisia");
});

test("Apply waits for the plan of the pattern on screen, and the dialog is loaded when asked for", () => {
  const dialog = readFileSync("src/features/table/NameInText.tsx", "utf8");
  assert.ok(dialog.includes("shown?.pattern === pattern ? shown.said : null"));
  assert.ok(dialog.includes("disabled={busy || !plan?.changes}"));
  assert.ok(readFileSync("src/features/table/BatchDialog.tsx", "utf8").includes('lazy(() => import("./NameInText"))'));
});

test("the one item's button writes only the draft, by Rust's rule, says a refusal, and its word goes with Apply", () => {
  const button = readFileSync("src/features/record/AddMaterial.tsx", "utf8");
  assert.ok(button.includes("nameApi.draft(") && button.includes(".type(f, text)") && !/nameApi\.write|tableSet/.test(button));
  assert.ok(button.includes("words: errorMessage(e)"));
  assert.ok(button.includes("said.text === textOf(form) && (!said.added || form.changed(f))"));
  assert.ok(readFileSync("src/features/table/NameInText.tsx", "utf8").includes("used.last = pattern;"), "the pattern last used is the button's");
});

test("the game's tooltip shows the name without its colour code", () => {
  const shown = (text: string) => itemTooltip((at) => (at.length === 1 && at[0] === "description" ? text : undefined)).description;
  assert.equal(shown("Sharp.\r\n{c5}[Enhancement: Lapisia]{/c}"), "Sharp.\r\n[Enhancement: Lapisia]");
  assert.equal(shown("No {code"), "No ");
});
