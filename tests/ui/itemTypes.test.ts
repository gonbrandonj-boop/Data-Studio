import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { Get } from "../../src/features/record/form.ts";
import { asksOnly, goodsFilter, goodsKinds, isLapis, menusOf, NO_FIND, withKind } from "../../src/features/record/goods.ts";
import { itemNumber } from "../../src/features/record/compareRows.ts";
import { itemCategory, itemKind, itemType, typesOf } from "../../src/features/record/item.ts";
import { quickFilters } from "../../src/features/table/quick.ts";

const ITEMS = "ITEM:items";
const item = (type: number, values: Record<string, string> = {}): Get =>
  Object.assign((path: (string | number)[]) => (path[0] === "key" ? String(type * 256 + 7) : path[0] === "fixed_record" && path.length === 2 ? (values[`b${path[1]}`] ?? "0") : (values[String(path[0])] ?? "0")), { added: false });
const has = (value: string, type: number) => value.split("|").some((r) => type * 256 >= Number(r.split("..")[0]) && type * 256 <= Number(r.split("..")[1]));
const everyTypeOfAll = Array.from({ length: 256 }, (_, t) => t);

test("a type no client has counts as itself", () => {
  for (const t of [93, 119, 187, 225, 228, 230, 232, 234, 236, 254]) {
    assert.equal(itemCategory(t), t);
    assert.equal(itemKind(t), "Item");
    assert.equal(itemType(item(t)), t);
  }
  assert.deepEqual(typesOf(1), [1, 45, 181]);
  assert.equal(itemKind(156), "Item");
  assert.equal(quickFilters(ITEMS, [])[0]!.choices.filter((c) => has(c.value, 93))[0]!.id, "other");
});
// ---- Available items (ItemList.tsx) and Compare items (CompareItems.tsx) ----

/** The types a search of Available items lists, by every part of its filter on the key. */
const found = (filter: string) => everyTypeOfAll.filter((t) => filter.split(", ").every((p) => !p.startsWith("key@") || has(p.slice(4), t)));
const search = (name: string) => withKind(NO_FIND, goodsKinds().find((k) => k.name === name)!);

test("an old client's items have their kinds in Available items and Compare items", () => {
  assert.deepEqual(found(goodsFilter(search("One-handed sword"))), [1, 45, 181]);
  assert.ok(!found(goodsFilter(search("All weapons"))).includes(93));
  assert.ok(found(goodsFilter({ ...NO_FIND, from: "5" })).includes(254), "254 is no lapis");
  assert.deepEqual([isLapis(30), isLapis(254)], [true, false]);
  assert.deepEqual([itemNumber(257), itemNumber(93 * 256 + 7)], ["One-handed sword, type 1, ID 1", "type 93, ID 7"]);
});
test("the list and the comparison ask the table they show", () => {
  const read = (name: string) => readFileSync(new URL(`../../src/features/record/${name}`, import.meta.url), "utf8");
  assert.match(read("useItemTable.ts"), /table = await api\.tableInfo\(got\.tableId\);/);
  assert.match(read("MerchantGoods.tsx"), /<ItemList[^>]*key=\{found\.table\.tableId\}[^>]*table=\{found\.table\}/);
  assert.match(read("MerchantGoods.tsx"), /<CompareItems table=\{found\.table\}/);
  assert.match(read("RecordEditor.tsx"), /<CompareItems table=\{info\}/);
  assert.match(read("useRecordEditor.tsx"), /<CompareItems\s+table=\{a\.info\}/);
  assert.match(read("CompareItems.tsx"), /<ItemList key=\{table\.tableId\}[^>]*table=\{table\}/);
  assert.match(read("ItemList.tsx"), /useGrid\(table\.tableId, /);
});

test("a filter of a column the item table does not have is not offered", () => {
  const all = menusOf(NO_FIND), without = (key: string) => all.filter((q) => asksOnly(q, (k) => k !== key)).map((q) => q.id);
  assert.deepEqual(all.map((q) => q.id), ["class", "faction", "names"]);
  assert.deepEqual([without("jobs"), without("family")], [["faction", "names"], ["class", "names"]]);
});
