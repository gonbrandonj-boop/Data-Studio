import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { linkSums, allThere, type LinkCheck } from "../../src/lib/links.ts";
import { closedPlaces, mayLeave, npcAskOf, npcChoices, npcLineWords, npcPlaceWords, npcTitle, type NpcPlace, type NpcPlan, type NpcWrong } from "../../src/lib/npcNumbers.ts";

const place = (standing: NpcPlace["standing"], why: string | null = null): NpcPlace => ({ title: "NpcQuest.SData", standing, why, tableId: null, archiveId: 1, entry: 2, file: null, found: 3, lines: [] });

test("a delete asks, and keeping the numbers is the choice until another is made", () => {
  const ask = { tableId: 1, about: "delete", rows: [4, 6] } as const;
  assert.equal(npcTitle({ ...ask, rows: [...ask.rows] }), "Delete 2 NPCs");
  const [keep, close] = npcChoices({ ...ask, rows: [4, 6] });
  assert.deepEqual(keep!.change, { op: "delete", rows: [4, 6], close: false });
  assert.deepEqual(close!.change, { op: "delete", rows: [4, 6], close: true });
});

test("each fault of Check links has its repairs", () => {
  const ops = (about: NpcWrong) => npcChoices({ tableId: 1, about, kind: 2 }).map((c) => c.change.op);
  assert.deepEqual(ops("gap"), ["fillGaps", "closeGaps"]);
  assert.deepEqual(ops("mismatch"), ["keyFromId", "idFromKey"]);
  assert.deepEqual(ops("twin"), ["apart"]);
  assert.ok(mayLeave({ op: "keyFromId", kind: 1 }) && !mayLeave({ op: "closeGaps", kind: 1 }));
});

test("a number refused for the gap it leaves asks what to do, and only when there is something to do", () => {
  const refused = { code: "npc_gap", message: "This would leave a gap", token: "4:66136" };
  const ask = npcAskOf(1, refused)!;
  assert.deepEqual(npcChoices(ask).map((c) => c.change), [false, true].map((close) => ({ op: "number", row: 4, key: 66136, close })));
  assert.equal(npcTitle(ask), "NPC number 1:600");
  assert.equal(npcChoices(npcAskOf(1, { ...refused, token: "4:66136:last" })!).length, 1);
  assert.equal(npcAskOf(1, { ...refused, token: undefined }), null);
  assert.deepEqual(npcAskOf(1, { code: "npc_numbers", message: "", token: "2" }), { tableId: 1, about: "mismatch", kind: 2 });
  assert.equal(npcAskOf(1, { code: "invalid_input", message: "", token: "2:3" }), null);
});

test("a place says whether it changes, and never that a closed one does", () => {
  assert.equal(npcPlaceWords(place("changes"), true), "3 values will change");
  assert.equal(npcPlaceWords(place("changes"), false), "3 values stay as they are");
  assert.match(npcPlaceWords(place("closed"), true), /Not open: it will not change/);
  assert.match(npcPlaceWords(place("fixed", "it is read-only"), true), /cannot be changed here: it is read-only/);
  const plan = { places: [place("closed"), place("changes"), place("unread")] } as NpcPlan;
  assert.equal(closedPlaces(plan).length, 1);
  assert.equal(npcLineWords({ what: "NPC Ann", was: "1:5", now: "1:4" }), "NPC Ann: 1:5 to 1:4");
});

test("a check with wrong NPC numbers does not say that all is well", () => {
  const check = { checked: 9, found: 0, npcNumbers: 2, notChecked: [], unread: [] } as unknown as LinkCheck;
  assert.equal(allThere(check, false), null);
  assert.equal(linkSums(check), "9 links looked up, 0 lead nowhere, 2 NPC numbers are wrong or missing");
});

test("every delete of the NPC list goes through the question", () => {
  const actions = readFileSync(new URL("../../src/features/table/useTableActions.ts", import.meta.url), "utf8");
  assert.match(actions, /tableRemoveRows\([^)]*\)\.catch\(\(e: unknown\) => \{\s+if \(!isImpact\(e\)\) return askAboutGap\(e, tableId, rows\);/);
  const form = readFileSync(new URL("../../src/features/record/FormFields.tsx", import.meta.url), "utf8");
  assert.match(form, /!at\.list\.oneNumber\?\.includes\(at\.column\.key\)\) return KEY;/, "Type and Type ID may be typed in the form: the Key follows");
});
