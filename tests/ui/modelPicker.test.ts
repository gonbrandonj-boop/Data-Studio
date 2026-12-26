// The record editor's model picker (ModelPicker.tsx, useModelPick.ts) as its pure rules drive it: the search, the keys,
// the preview's draft, putting back, a number in no catalog, and the catalog asked again when an item's type changes.

import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import type { FieldEdit, Step } from "../../src/lib/api.ts";
import { placeKeys, put, writeField, type Get, type Write } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import {
  askKey, askedEdits, caughtUp, comboKey, listStart, marked, modelLabel, moveActive, notInCatalog, openable, peekEdits, searchModels, shownChoices, skinTyped, skinWhere, usedBy,
  type Choice, type ModelChoices, type SkinChoice,
} from "../../src/features/record/modelPick.ts";

const choice = (model: number, name: string, uses = 0): Choice => ({ model, row: model, name, uses });
const MONSTERS: ModelChoices = {
  catalog: "Monster\\Monster.MON", archiveId: 3, entry: 9, list: "records", note: null, rows: "monsters",
  models: [choice(0, "Wolf_01.3DC", 2), choice(1, "Bear.3DC"), choice(2, ""), choice(21, "wolf_king.3DC", 1), choice(217, "Wolf_02.3DC", 14)],
};
const fieldOf = (typeName: string, get: Get) => formOf(typeName, get).flatMap((g) => g.fields).find((f) => f.control === "model");

// ---- each entry --------------------------------------------------------------------------------------------------------

test("each model shows its number, its file name and how many rows of the table use it", () => {
  assert.equal(usedBy(14, "monsters"), "used by 14 monsters");
  assert.equal(usedBy(1, "monsters"), "used by 1 monster");
  assert.equal(usedBy(1, "NPCs"), "used by 1 NPC");
  assert.equal(usedBy(0, "items"), "unused");
  assert.equal(modelLabel(MONSTERS, "217"), "Wolf_02.3DC (217)");
  // A record without a mesh is named by its number.
  assert.equal(modelLabel(MONSTERS, "2"), "Model 2 (2)");
});

// ---- the search --------------------------------------------------------------------------------------------------------

test("the search narrows the list by part of a name or a number, the model of that very number first", () => {
  const models = (q: string) => searchModels(MONSTERS.models, q).map((c) => c.model);
  assert.deepEqual(models(""), [0, 1, 2, 21, 217]);
  assert.deepEqual(models("wolf"), [0, 21, 217]);
  assert.deepEqual(models("WOLF 02"), [217]);
  assert.deepEqual(models("21"), [21, 217]);
  assert.deepEqual(models("217"), [217]);
  // A number with nothing of its own lists what holds it, and words of a name and a number both narrow.
  assert.deepEqual(models("1"), [1, 21, 217, 0]);
  assert.deepEqual(models("model 2"), [2]);
  assert.deepEqual(models("zebra"), []);
});

test("the match is marked in the name", () => {
  assert.deepEqual(marked("Wolf_02.3DC", "wolf"), [{ text: "Wolf", hit: true }, { text: "_02.3DC", hit: false }]);
  assert.deepEqual(marked("Wolf_02.3DC", "02 wolf"), [{ text: "Wolf", hit: true }, { text: "_", hit: false }, { text: "02", hit: true }, { text: ".3DC", hit: false }]);
  assert.deepEqual(marked("Bear.3DC", ""), [{ text: "Bear.3DC", hit: false }]);
  assert.deepEqual(marked("aaa", "a"), [{ text: "aaa", hit: true }]);
});

// ---- the keys ----------------------------------------------------------------------------------------------------------

test("arrows open and move, Enter chooses, Escape closes and puts back; closed, Escape is the window's", () => {
  assert.equal(comboKey(false, "ArrowDown"), "open");
  assert.equal(comboKey(false, "ArrowUp"), "open");
  assert.equal(comboKey(false, "Enter"), null);
  assert.equal(comboKey(false, "Escape"), null);
  assert.equal(comboKey(true, "ArrowDown"), "move");
  assert.equal(comboKey(true, "End"), "move");
  assert.equal(comboKey(true, "Enter"), "choose");
  assert.equal(comboKey(true, "Escape"), "putBack");
  assert.equal(comboKey(true, "Tab"), "putBack");
  assert.equal(comboKey(true, "a"), null);
  assert.equal(moveActive(0, "ArrowDown", 5), 1);
  assert.equal(moveActive(4, "ArrowDown", 5), 4);
  assert.equal(moveActive(0, "ArrowUp", 5), 0);
  assert.equal(moveActive(1, "PageDown", 20), 9);
  assert.equal(moveActive(15, "PageDown", 20), 19);
  assert.equal(moveActive(3, "PageUp", 20), 0);
  assert.equal(moveActive(3, "Home", 20), 0);
  assert.equal(moveActive(3, "End", 20), 19);
  assert.equal(moveActive(0, "ArrowDown", 0), -1);
});

// ---- the preview -------------------------------------------------------------------------------------------------------

test("a model looked at is drawn as a draft that changes nothing: the window's draft stays as it was", () => {
  const get: Get = (p) => (p[0] === "fixed_record" ? (p[1] === 2 ? "5" : "0") : p[0] === "key" ? String(1 << 8) : p[0] === "model" ? "5" : "0");
  const model = fieldOf("Item", get)!;
  const writes = (n: number) => writeField(model, get, String(n)).map(({ path, text }) => ({ path, text }));
  // The item's Model is its column and its record's byte 2: the picker writes those and nothing else.
  assert.deepEqual(writes(9), [{ path: ["model"], text: "9" }, { path: ["fixed_record", 2], text: "9" }]);
  const draft = put(new Map<string, Write>(), get, [{ path: ["icon"], text: "3" }]);
  const edits: FieldEdit[] = [...draft.values()];
  const peek = peekEdits(edits, writes(9));
  assert.deepEqual(peek, [{ path: ["icon"], text: "3" }, { path: ["model"], text: "9" }, { path: ["fixed_record", 2], text: "9" }]);
  // Nothing is in the draft for it, and a second model looked at replaces the first.
  assert.equal(draft.size, 1);
  assert.deepEqual(edits, [{ path: ["icon"], text: "3" }]);
  assert.deepEqual(peekEdits(peek, writes(12)), [{ path: ["icon"], text: "3" }, { path: ["model"], text: "12" }, { path: ["fixed_record", 2], text: "12" }]);
});

test("a wing's Model picks its template (record bytes 114-115), both bytes written, and choosing asks for no other catalog", () => {
  const get: Get = (p) => (p[0] === "key" ? String(121 << 8) : p[0] === "fixed_record" ? (p[1] === 0 ? "121" : p[1] === 114 ? "44" : p[1] === 115 ? "1" : "0") : "0");
  const field = fieldOf("Item", get)!;
  assert.equal(field.label, "Model");
  const writes = writeField(field, get, "300").map(({ path, text }) => ({ path, text }));
  assert.deepEqual(writes, [{ path: ["fixed_record", 114], text: "44" }, { path: ["fixed_record", 115], text: "1" }]);
  const model = field.at.flatMap(placeKeys);
  assert.deepEqual(model, ['["fixed_record",114]', '["fixed_record",115]']);
  assert.deepEqual(askedEdits(writes, model), []);
});

test("a chosen model stays on the stage until the draft with it is seen; put back, the stage is the draft again", () => {
  const edits: FieldEdit[] = [{ path: ["model"], text: "9" }];
  assert.equal(caughtUp(undefined, edits), false); // the draft is still on its way
  assert.equal(caughtUp([{ path: ["model"], text: "9" }], edits), false); // another answer, not this draft's
  assert.equal(caughtUp(edits, edits), true);
  // Chosen back to what is stored: the draft is empty, and nothing is waited for.
  assert.equal(caughtUp(undefined, []), true);
});

// ---- words -------------------------------------------------------------------------------------------------------------

test("a number in no catalog says so, and why there is no catalog is said as it came", () => {
  assert.equal(notInCatalog(MONSTERS, "300"), "300 is not a model of Monster.MON: the game draws nothing for it");
  // The number stays in sight wherever the field's value is shown (locked, "was", the second copy).
  assert.equal(modelLabel(MONSTERS, "300"), "300 (not in Monster.MON)");
  assert.equal(notInCatalog(MONSTERS, "217"), null);
  // Text that is no number yet is the number box's to judge.
  assert.equal(notInCatalog(MONSTERS, "2x"), null);
  assert.equal(notInCatalog(null, "300"), null);
  const why = { why: "This item type has no model of its own: the game draws none for it" };
  assert.equal(notInCatalog(why, "300"), null);
  assert.equal(modelLabel(why, "300"), "300");
  assert.equal(modelLabel(null, "300"), "300");
});

// ---- the catalog follows the row ---------------------------------------------------------------------------------------

test("the catalog is asked again when an item's type or a monster's level changes, not when a model is looked at or chosen", () => {
  const model = ["[\"model\"]", "[\"fixed_record\",2]"];
  const chosen: FieldEdit[] = [{ path: ["model"], text: "9" }, { path: ["fixed_record", 2], text: "9" }];
  assert.deepEqual(askedEdits(chosen, model), []);
  const retyped: FieldEdit[] = [...chosen, { path: ["key"], text: String((17 << 8) | 1) }];
  assert.deepEqual(askedEdits(retyped, model), [{ path: ["key"], text: "4353" }]);
  const level: FieldEdit[] = [{ path: ["level"], text: "1000" }];
  assert.deepEqual(askedEdits(level, ["[\"model\"]"]), level);
  // Only what picks the catalog is asked with: the type, the body that wears it (its columns and their bytes
  // 6, 7-12 and 38 of the fixed record), the fixed record's type and Episode 8 bytes (0, 95), a monster's level.
  const route: FieldEdit[] = [
    { path: ["family"], text: "1" }, { path: ["jobs", 2], text: "1" }, { path: ["special"], text: "3" }, { path: ["fixed_record", 0], text: "121" },
    { path: ["fixed_record", 6], text: "1" }, { path: ["fixed_record", 9], text: "1" }, { path: ["fixed_record", 38], text: "3" }, { path: ["fixed_record", 95], text: "1" },
  ];
  const other: FieldEdit[] = [{ path: ["name"], text: "Axe" }, { path: ["fixed_record", 40], text: "7" }, { path: ["description"], text: "x" }, { path: ["required_level"], text: "9" }];
  assert.deepEqual(askedEdits([...other, ...route], model), route);
});

// ---- the fields --------------------------------------------------------------------------------------------------------

test("the » opens a model of the catalog that has a row, locked or not; else nothing to open", () => {
  // A read-only NpcQuest.SData keeps the way to its body's Npc.MON record, as PortraitBody gave it.
  assert.equal(openable(MONSTERS, "217")?.model, 217);
  assert.equal(openable(MONSTERS, " 21 ")?.model, 21);
  assert.equal(openable(MONSTERS, "300"), null);
  assert.equal(openable(MONSTERS, "2x"), null);
  assert.equal(openable({ ...MONSTERS, list: null }, "217"), null); // a cloak profile's controls are no rows
  assert.equal(openable({ ...MONSTERS, models: [{ ...choice(217, "x"), row: null }] }, "217"), null);
  assert.equal(openable({ why: "Monster.MON is in none of the open archives" }, "217"), null);
  assert.equal(openable(null, "217"), null);
});

test("a current model past the first 300 opens the list on a page that holds it, marked; Enter keeps it, arrows move from it", () => {
  // A catalog of 400 models, the row's model 350.
  const big = Array.from({ length: 400 }, (_, i) => choice(i, `Wolf_${i}.3DC`));
  const all = searchModels(big, "");
  const at = all.findIndex((c) => c.model === 350);
  const start = listStart(all.length, at, 300);
  const shown = all.slice(start, start + 300);
  const active = at - start;
  assert.equal(shown[active]?.model, 350); // marked and drawn: Enter chooses 350 itself
  assert.equal(shown[moveActive(active, "ArrowDown", shown.length)]?.model, 351);
  assert.equal(shown[moveActive(active, "ArrowUp", shown.length)]?.model, 349);
  // A model on the first page opens the first page, as before; a short catalog is one page.
  assert.equal(listStart(400, 10, 300), 0);
  assert.equal(listStart(400, 299, 300), 0);
  assert.equal(listStart(50, 49, 300), 0);
  assert.equal(listStart(1000, 500, 300), 350);
  assert.equal(listStart(400, -1, 300), 0); // no current model
});

test("until the catalog of the row as it is now is read, the list shown is the one before: choosing by name waits", () => {
  const at = (row: number) => ({ tableId: 9002, list: ["monsters"] as Step[], row, model: ["[\"model\"]"], client: false });
  const read = { key: askKey(at(1), [], [0, 0]), choices: MONSTERS };
  assert.deepEqual(shownChoices(read, askKey(at(1), [], [0, 0])), { choices: MONSTERS, reading: false });
  // The model typed or chosen is not what the catalog is asked with: the list is still the row's.
  assert.equal(shownChoices(read, askKey(at(1), [{ path: ["model"], text: "21" }], [0, 0])).reading, false);
  // Nor is a name typed: the picker stays on while one types elsewhere.
  assert.equal(shownChoices(read, askKey(at(1), [{ path: ["display_name"], text: "Grey Wolf" }], [0, 0])).reading, false);
  // Another row, a level or a type typed, the table or another changed: the list shown is the one before until read again.
  const level: FieldEdit[] = [{ path: ["level"], text: "1000" }];
  for (const key of [askKey(at(2), [], [0, 0]), askKey(at(1), level, [0, 0]), askKey(at(1), [], [1, 0]), askKey(at(1), [], [0, 1])]) {
    assert.deepEqual(shownChoices(read, key), { choices: MONSTERS, reading: true });
  }
  assert.deepEqual(shownChoices(null, askKey(at(1), [], [0, 0])), { choices: null, reading: true });
});

test("the list's scrollbar scrolls it: the box keeps the keys, a held button or a still mouse points at nothing, and only keys scroll to a row", () => {
  const src = readFileSync(new URL("../../src/features/record/ModelPicker.tsx", import.meta.url), "utf8");
  assert.match(src, /role="listbox"[\s\S]{0,200}onMouseDown=\{\(e\) => e\.preventDefault\(\)\}/);
  assert.ok(src.includes("onMouseMove={(e) => e.buttons === 0 && (e.movementX || e.movementY) && at !== active && point(at)}"));
  assert.match(src, /if \(open && byKey\.current\) listRef/);
});

// ---- a weapon skin -----------------------------------------------------------------------------------------------------

const SKIN: SkinChoice = { skin: 263, weapon: 1, entry: 40, row: 5, sides: [{ column: "weapon", faction: "Alliance of Light", model: 12 }, { column: "weapon1", faction: "Union of Fury", model: 0 }] };

test("a weapon skin's model is asked again when its skin number changes, and says where it is kept", () => {
  // Its skin number is bytes 114-117 of the fixed record.
  const skin: FieldEdit[] = [114, 115, 116, 117].map((at) => ({ path: ["fixed_record", at], text: "1" }));
  assert.deepEqual(askedEdits([...skin, { path: ["fixed_record", 118], text: "1" }], ["[\"model\"]"]), skin);
  assert.match(skinWhere(SKIN), /^Stored in DBWeaponSkinData \(skin 263, type 1\)\. A choice is written to that table at once/);
  assert.match(skinWhere({ ...SKIN, row: null }), /has no row for it yet: choosing a model adds one/);
  assert.match(skinWhere({ ...SKIN, entry: null }), /this client has none/);
});

test("a skin model typed is written once it is a model number that differs from its row's", () => {
  assert.equal(skinTyped("40", 12), 40);
  assert.equal(skinTyped(" 0 ", 12), 0);
  assert.equal(skinTyped("12", 12), null, "the row's own");
  assert.equal(skinTyped("65536", 12), null, "past a model number");
  assert.equal(skinTyped("x", 12), null);
});

test("a weapon skin's Model picks per faction from its weapon's catalog and writes its DBWeaponSkinData row behind the window", () => {
  const fields = readFileSync(new URL("../../src/features/record/FormFields.tsx", import.meta.url), "utf8");
  assert.match(fields, /c\.skin\) return <SkinModel models=\{models\} choices=\{c\} skin=\{c\.skin\}/);
  const field = readFileSync(new URL("../../src/features/record/SkinModel.tsx", import.meta.url), "utf8");
  // One picker per faction that may use it, named by its faction; the note says where the model is kept.
  assert.match(field, /skin\.sides\.map\(\(side\) =>/);
  assert.match(field, /label=\{`\$\{label\}, \$\{side\.faction\}`\}/);
  // Looking at a faction's model draws it as that faction sees it.
  assert.match(field, /onLook=\{\(model\) => models\.lookSkin\(model, side\.column\)\} onChoose=\{choose\}/);
  assert.ok(field.includes("{skinWhere(skin)}"));
  const hook = readFileSync(new URL("../../src/features/record/useModelPick.ts", import.meta.url), "utf8");
  // Written as one change of that table, opened behind what is in front; the stage draws the model looked at or chosen.
  assert.match(hook, /showTable\(info, openStart\(\), false\);\s*useApp\.setState\(\{ activeTab: front \}\)/);
  assert.match(hook, /invoke<TableState>\("legacy_skin_model_set"/);
  assert.match(hook, /track\(id, useApp\.getState\(\)\.runAfterSave\(id, write, true/);
  const editor = readFileSync(new URL("../../src/features/record/RecordEditor.tsx", import.meta.url), "utf8");
  assert.ok(editor.includes(": models.skinModel;") && editor.includes("skinModel={skinModel}"));
  // The write sends the keys the Rust side takes, and is registered.
  const rust = readFileSync(new URL("../../src-tauri/src/commands/model_choices.rs", import.meta.url), "utf8");
  assert.match(hook, /\{ item, skinTableId: id, column, model \}/);
  assert.match(hook, /const item = \{ tableId: at\.tableId, list: at\.list, row: at\.row, draft: askedEdits\(edits, at\.model\) \}/);
  assert.match(rust, /pub async fn legacy_skin_model_set\(\s*app: AppHandle,\s*item: SkinItem,\s*skin_table_id: u64,\s*column: String,\s*model: u16,\s*\)/);
  assert.match(rust, /pub struct SkinItem \{\s*pub table_id: u64,\s*pub list: ListPath,\s*pub row: usize,\s*#\[serde\(default\)\]\s*pub draft: Vec<FieldEdit>,/);
  const lib = readFileSync(new URL("../../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.ok(lib.includes("commands::model_choices::legacy_skin_model_set,"));
});
