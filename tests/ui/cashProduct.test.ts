import assert from "node:assert/strict";
import test from "node:test";
import { bundleNote, bundleTotal, CODE_BYTES, codeNotes, freeGoodsId, goodsIdNotes, NAME_BYTES, nameNote, type Other } from "../../src/features/record/cashProduct.ts";
import type { Slot } from "../../src/features/record/goods.ts";

const slot = (step: number, type: number, id: number, count: number): Slot => ({ step, type, id, typed: false, along: [String(count)] });
const other = (row: number, code: string, name = ""): Other => ({ row, name, code });

test("an item of a product: a count of 0, a count without an item, and the same item twice are said", () => {
  const slots = [slot(0, 25, 69, 3), slot(1, 0, 0, 0), slot(2, 0, 0, 7), slot(3, 25, 69, 1), slot(4, 1, 1, 0)];
  assert.equal(bundleNote(slots[0]!, 0, slots), undefined);
  assert.equal(bundleNote(slots[1]!, 1, slots), undefined);
  assert.equal(bundleNote(slots[2]!, 2, slots), "A count of 7 without an item");
  assert.equal(bundleNote(slots[3]!, 3, slots), "The same item as place 1");
  assert.equal(bundleNote(slots[4]!, 4, slots), "A count of 0");
  assert.deepEqual(bundleTotal(slots), { items: 2, pieces: 4 }); // 25:69 twice (3 + 1) and 1:1 with none
  assert.deepEqual(bundleTotal([]), { items: 0, pieces: 0 });
});

test("a name is said to be cut only past the client's 50 bytes", () => {
  assert.equal(nameNote("x".repeat(NAME_BYTES)), undefined);
  assert.match(nameNote("x".repeat(NAME_BYTES + 1)) ?? "", /first 50 bytes.*51 letters/);
});

test("a code: none, too long, the same as another product's, and one that differs only in capitals", () => {
  assert.deepEqual(codeNotes("", [other(3, "")]), ["No code: the client can never ask for this product"]);
  assert.deepEqual(codeNotes("Basic_1", [other(2, "Basic_2"), other(5, "Other")]), []);
  assert.deepEqual(codeNotes("Basic_1", [other(2, "Basic_1", "Runes"), other(9, "Basic_1")]), ["The same code as row 2 (Runes), row 9: only the first of them in the file is found"]);
  const folded = codeNotes("basic_1", [other(2, "Basic_1", "Runes"), other(4, "BASIC_1")]);
  assert.equal(folded.length, 1);
  assert.match(folded[0]!, /^Differs only in capitals from "Basic_1" of row 2 \(Runes\), "BASIC_1" of row 4: a server whose database does not tell capitals apart/);
  // Both at once: one the same, one in other capitals.
  assert.equal(codeNotes("a", [other(1, "a"), other(2, "A")]).length, 2);
  assert.equal(codeNotes("x".repeat(CODE_BYTES), []).length, 0);
  assert.match(codeNotes("x".repeat(CODE_BYTES + 1), [])[0]!, /^At most 21 bytes of a code can match: this one has 22 letters/);
});

test("more products with the code than were read is said, never passed over", () => {
  assert.deepEqual(codeNotes("a", [other(1, "a")], true), ["The same code as row 1 and more: only the first of them in the file is found"]);
  assert.deepEqual(codeNotes("a", [], true), ["More products than were read have a code like this one: look at them in the table"]);
});

test("an item number whose id is above 255 is said as the game reads it", () => {
  const slots = [slot(0, 1, 300, 1)];
  assert.equal(bundleNote(slots[0]!, 0, slots), "Above 255: the game reads the low byte of each, 1, 44");
});

test("a free goods id is the lowest from 1 that no product has", () => {
  assert.equal(freeGoodsId([]), 1);
  assert.equal(freeGoodsId([0, 0, 0]), 1); // 0 is no id
  assert.equal(freeGoodsId([1, 2, 3, 5]), 4);
  assert.equal(freeGoodsId([3, 1, 2]), 4);
  assert.equal(freeGoodsId(new Set([2, 3])), 1);
});

test("a goods id others have is said; 0 in a client that is not Episode 8 says nothing; Episode 8's range is its count of products", () => {
  assert.deepEqual(goodsIdNotes(0, [other(1, "a"), other(2, "b")], 776, false), []);
  assert.deepEqual(goodsIdNotes(7, [other(4, "a")], 776, false), ["Another product has goods id 7 (row 4)"]);
  assert.deepEqual(goodsIdNotes(7, [], 776, false), []);
  const many = goodsIdNotes(7, [1, 2, 3, 4, 5, 6].map((r) => other(r, "c")), 776, false);
  assert.deepEqual(many, ["6 other products have goods id 7 (row 1, row 2, row 3, row 4, row 5, …)"]);
  assert.deepEqual(goodsIdNotes(0, [other(1, "a")], 10, true), ["Another product has goods id 0 (row 1)", "Episode 8 lists only the goods ids 1 to 10, the number of products"]);
  assert.deepEqual(goodsIdNotes(10, [], 10, true), []);
  assert.deepEqual(goodsIdNotes(11, [], 10, true), ["Episode 8 lists only the goods ids 1 to 10, the number of products"]);
});
