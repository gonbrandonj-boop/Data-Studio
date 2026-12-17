import { test } from "node:test";
import assert from "node:assert/strict";
import { readCodeFont } from "../../src/lib/codeFont.ts";

const read = (kept: string | null) => readCodeFont({ getItem: () => kept });

test("a kept font and size are read", () => {
  assert.deepEqual(read('{"font":"Consolas","size":16}'), { font: "Consolas", size: 16 });
});
test("what is missing, damaged or not a choice is the studio's own", () => {
  const own = { font: "", size: 12.5 };
  for (const kept of [null, "", "null", "{", "[]", "3", '{"font":"x; color: red","size":900}', '{"font":4,"size":"16"}']) assert.deepEqual(read(kept), own, String(kept));
  assert.deepEqual(read('{"size":20}'), { font: "", size: 20 });
  assert.deepEqual(readCodeFont({ getItem: () => { throw new Error("blocked"); } }), own);
});
