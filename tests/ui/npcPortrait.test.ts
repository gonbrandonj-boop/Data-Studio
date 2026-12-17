import assert from "node:assert/strict";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { checkField, normal } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import { portraitOf, portraitText, portraitView } from "../../src/features/record/portrait.ts";

test("the portrait shown is the picture of the Portrait model in the form", () => {
  assert.deepEqual(portraitOf("38"), { model: 38 });
  const got = { model: 38, url: "blob:38" };
  assert.deepEqual(portraitView(portraitOf("38"), got), { url: "blob:38" });
});

test("a changed Portrait model shows its own picture, never the one before", () => {
  const before = { model: 38, url: "blob:38" };
  // Typed 40: the picture of 38 goes at once, while 40's is on its way.
  assert.deepEqual(portraitView(portraitOf("40"), before), { text: "Loading the portrait…" });
  assert.deepEqual(portraitView(portraitOf("40"), { model: 40, url: "blob:40" }), { url: "blob:40" });
  assert.deepEqual(portraitView(portraitOf("38"), null), { text: "Loading the portrait…" });
});

test("a Portrait model without a picture says so in words", () => {
  const why = "interface\\NpcFace\\999.tga is not in this client";
  assert.deepEqual(portraitView(portraitOf("999"), { model: 999, why }), { text: why, status: true });
  // Words that belong to another number are not shown either.
  assert.deepEqual(portraitView(portraitOf("38"), { model: 999, why }), { text: "Loading the portrait…" });
});

test("text in the field that cannot be written is said in words, never shown as the last good number's picture", () => {
  // An NPC: Portrait model 38 is stored and its picture is shown.
  const stored = (p: Step[]) => (p[0] === "model" ? "38" : "0");
  const field = formOf("Npc", stored).flatMap((g) => g.fields).find((f) => f.label === "Portrait model")!;
  const shown = { model: 38, url: "blob:38" };
  // As RecordEditor's `type` keeps it: text that checks out goes to the draft as the table reads it, and stays typed only
  // when it reads otherwise; text that does not check out stays typed with its reason, and the draft keeps 38.
  const typing = (text: string) => {
    const why = checkField(field, stored, text, () => "int");
    const drafted = why === null ? normal("int", text) : "38";
    const typed = why !== null || drafted !== text ? { text, why } : undefined;
    return portraitView(portraitOf(portraitText(typed, drafted)), shown);
  };
  for (const text of ["4x", ""]) {
    const view = typing(text);
    assert.ok("text" in view && view.status && /not a number/.test(view.text), JSON.stringify(view));
  }
  assert.deepEqual(typing("0x26"), { url: "blob:38" }); // 38 written another way
  assert.deepEqual(typing("40"), { text: "Loading the portrait…" });
});
