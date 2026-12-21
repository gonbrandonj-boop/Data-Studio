import { test } from "node:test";
import assert from "node:assert/strict";
import { atlasCache, iconChanges, pngSize } from "../../src/features/table/atlases.ts";

const cell = (file: string, fallback: string | null = null) => ({ file, fallback, columns: 4, rows: 16, column: 0, row: 0 });
const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
const MISS = "interface\\icon\\02.dds is in none of the open archives";

/** A fake command: atlases named in `fail` are refused as the backend refuses ({ code, message }), others load. */
function fake(fail: Set<string>) {
  const loads: string[] = [];
  const revoked: string[] = [];
  const cache = atlasCache({
    load: (file) => {
      loads.push(file);
      return fail.has(file) ? Promise.reject({ code: "not_found", message: MISS }) : Promise.resolve(new ArrayBuffer(1));
    },
    url: () => `blob:${loads.length}`,
    revoke: (url) => void revoked.push(url),
  });
  return { cache, loads, revoked };
}

test("a refused atlas keeps the command's reason, named by its atlas", async () => {
  const { cache } = fake(new Set(["02.dds"]));
  cache.get(cell("02.dds"));
  await settle();
  assert.equal(cache.get(cell("02.dds")).error, `Icon atlas interface\\icon\\02.dds: ${MISS}`);
  const thrown = atlasCache({ load: () => Promise.reject(new Error("boom")), url: () => "", revoke: () => {} });
  thrown.get(cell("01.dds"));
  await settle();
  assert.equal(thrown.get(cell("01.dds")).error, "Icon atlas interface\\icon\\01.dds: boom");
});

test("a refusal with no value says so, never 'undefined' or 'null'", async () => {
  for (const value of [undefined, null]) {
    const cache = atlasCache({ load: () => Promise.reject(value), url: () => "", revoke: () => {} });
    cache.get(cell("01.dds"));
    await settle();
    assert.equal(cache.get(cell("01.dds")).error, "Icon atlas interface\\icon\\01.dds: no reason was given");
  }
});

test("only failed atlases are fetched again after retryFailed, and their sprites are woken", async () => {
  const { cache, loads } = fake(new Set(["02.dds"]));
  const bad = cache.get(cell("02.dds"));
  cache.get(cell("01.dds"));
  await settle();
  let woken = 0;
  bad.on.add(() => woken++);
  cache.retryFailed();
  assert.equal(woken, 1);
  cache.get(cell("01.dds"));
  cache.get(cell("02.dds"));
  assert.deepEqual(loads, ["02.dds", "01.dds", "02.dds"]);
});

test("an editor reports the first failure once, again after clear", () => {
  const { cache } = fake(new Set());
  assert.equal(cache.reportOnce(), true);
  assert.equal(cache.reportOnce(), false);
  cache.clear();
  assert.equal(cache.reportOnce(), true);
});

test("one fetch per atlas file and fallback; a fetch that settles after clear is dropped", async () => {
  const { cache, loads, revoked } = fake(new Set());
  const a = cache.get(cell("01.dds"));
  assert.equal(cache.get(cell("01.dds")), a);
  cache.get(cell("01.dds", "icon_somo.dds"));
  await settle();
  assert.deepEqual(loads, ["01.dds", "01.dds"]);
  assert.ok(a.url);
  const late = cache.get(cell("03.dds"));
  cache.clear();
  await settle();
  assert.equal(late.url, undefined);
  assert.equal(revoked.length, 2);
});

test("clearing wakes the sprites an atlas is drawn in before its picture goes", async () => {
  const { cache, revoked } = fake(new Set());
  const a = cache.get(cell("01.dds"));
  await settle();
  const order: string[] = [];
  a.on.add(() => order.push(`woken, ${revoked.length} gone`));
  cache.clear();
  assert.deepEqual(order, ["woken, 0 gone"], "the sprite asks again while its old picture is still there");
  assert.equal(revoked.length, 1);
  assert.notEqual(cache.get(cell("01.dds")), a, "the next sprite fetches the sheet again");
});

test("the icons are read again when the change list touches the icon folder, and only then", () => {
  const rows = [
    { id: 1, text: "Replace Item\\Item.SData (4,104 bytes, written here)" },
    { id: 2, text: "Replace interface\\icon\\11.dds (174,904 bytes, written here)" },
    { id: 5, text: "Add Interface\\Icon\\90.dds (2,048 bytes, from C:\\art\\90.dds)" },
  ];
  assert.equal(iconChanges(rows), "2,5");
  assert.equal(iconChanges(rows.slice(0, 1)), "");
  assert.equal(iconChanges(undefined), "");
  // A second picture for the same icon is a new change: its number differs.
  assert.notEqual(iconChanges([{ id: 6, text: rows[1]!.text }]), iconChanges([rows[1]!]));
});

test("a sheet's size is read from its PNG header, and kept with the atlas", async () => {
  const png = new ArrayBuffer(33);
  const v = new DataView(png);
  [0x89504e47, 0x0d0a1a0a, 13, 0x49484452, 128, 256].forEach((n, i) => v.setUint32(i * 4, n));
  assert.deepEqual(pngSize(png), [128, 256]);
  assert.equal(pngSize(new ArrayBuffer(1)), undefined);
  assert.equal(pngSize(new ArrayBuffer(64)), undefined, "not a PNG");
  const cache = atlasCache({ load: () => Promise.resolve(png), url: () => "blob:1", revoke: () => {} });
  const a = cache.get(cell("01.dds"));
  await settle();
  assert.deepEqual(a.size, [128, 256]);
});
