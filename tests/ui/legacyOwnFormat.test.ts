import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { builtText, fileOf, formatBuilt, hotspotBoxes, hotspotOf, isCursor, listenChoices, listensHere, pictureKey, picturesOf, readOnly, replacesOwn, splitName } from "../../src/features/legacy/ownRules.ts";
import type { SoundInfo, TextureInfo } from "../../src/lib/api.ts";

const CUBE = "Read-only: DDS cube and volume textures are not written here";
const IMA = "Read-only: this sound is IMA ADPCM: the studio plays it but writes no IMA ADPCM, so it is not replaced here";
const picture = (container: string, readOnlyReason: string | null) => ({ container, readOnlyReason }) as TextureInfo;
const sound = (container: string, readOnlyReason: string | null) => ({ current: { container }, readOnlyReason }) as SoundInfo;

test("a picture written back in its own form has no Read-only badge, a cube map has one", () => {
  assert.equal(readOnly(picture("TGA", null)), false);
  assert.equal(readOnly(picture("DDS DXT5", CUBE)), true);
});

test("a WAV gets Replace and Save; an ADPCM one is saved here, but is replaced only once it is PCM", () => {
  const wav = sound("WAV", null);
  assert.deepEqual([replacesOwn(wav), replacesOwn({ ...wav, adpcm: true })], [true, false]);
  assert.deepEqual([listensHere(wav), readOnly(wav)], [false, false]);
  const ima = sound("refused", IMA);
  assert.deepEqual([listensHere(ima), readOnly(ima)], [true, true]);
});
test("Save as offers the entry's own name and kind", () => {
  assert.deepEqual(splitName("interface\\icon\\01.DDS"), ["01", "dds"]);
  assert.deepEqual(splitName("Sound\\noext"), ["noext", ""]);
});

test("the words after a replacement name the kind kept and every note", () => {
  assert.equal(builtText({ kind: "dds", notes: ["The picture is now 16x16."] }), "Built as a DDS like the file it replaces. The picture is now 16x16.");
});

test("a chosen format is named in the words said, with the size before and after", () => {
  assert.equal(builtText({ kind: "dds", chosen: "DDS DXT5", notes: [] }), "Built as DDS DXT5, the format you chose.");
  assert.equal(formatBuilt("DDS 32-bit", 43 * 1024, 341 * 1024), "Built as DDS 32-bit: 341 KiB, now 43.0 KiB. Compare it, then save it.");
});

test("a replacement made from the file itself names no image file", () => {
  assert.equal(fileOf("D:\\art\\new.png", "this texture"), "new.png");
  assert.equal(fileOf("", "this texture"), "this texture");
});

test("once a replacement is built, Listen offers the original and the replacement, each named", () => {
  const refused = sound("refused", null);
  assert.deepEqual(listenChoices(refused), [{ label: "Listen", replacement: false }]);
  const replaced = { ...refused, replacement: { size: 4 } } as unknown as SoundInfo;
  assert.deepEqual(listenChoices(replaced), [
    { label: "Listen (original)", replacement: false },
    { label: "Listen (replacement)", replacement: true },
  ]);
  assert.deepEqual(listenChoices(sound("WAV", null)), []);
});

test("a cursor gets Replace with a hotspot; both empty keep its own, two whole numbers set one", () => {
  assert.equal(isCursor(picture("CUR 24-bit, hotspot 0, 0", null)), true);
  assert.equal(isCursor(picture("TGA", null)), false);
  assert.equal(hotspotOf("", " "), null);
  assert.deepEqual(hotspotOf("3", " 12 "), [3, 12]);
  for (const [x, y] of [["3", ""], ["-1", "2"], ["1.5", "2"], ["65536", "0"], ["a", "1"]]) assert.throws(() => hotspotOf(x!, y!), /two whole numbers/);
});

test("while a replacement waits, the boxes show its hotspot, locked, and say why", () => {
  const typed: [string, string] = ["7", "8"];
  const free = hotspotBoxes({ replacement: null, hotspot: null }, typed);
  assert.deepEqual(free, { values: typed, locked: null });
  const waiting = { replacement: {}, hotspot: [3, 2] } as unknown as Parameters<typeof hotspotBoxes>[0];
  const shown = hotspotBoxes(waiting, typed);
  assert.deepEqual(shown.values, ["3", "2"]);
  assert.match(shown.locked ?? "", /Replace again/);
  const kept = hotspotBoxes({ ...waiting, hotspot: null }, typed);
  assert.deepEqual(kept.values, ["", ""]);
  assert.match(kept.locked ?? "", /the cursor's own/);
});

test("a format change, Replace and the saves of a texture share one busy flag, the editor's", () => {
  const read = (file: string) => readFileSync(new URL(`../../src/features/${file}`, import.meta.url), "utf8");
  const editor = read("TextureEditor.tsx");
  for (const part of ["TextureFormat", "OwnPicture"]) assert.match(editor, new RegExp(`<${part} [^\n]*busy=\\{busy\\} setBusy=\\{setBusy\\}`));
  assert.doesNotMatch(read("TextureFormat.tsx"), /\[busy, setBusy\] = useState/);
  const picture = read("legacy/OwnFormat.ts").split("export function OwnPicture")[1]!.split("export function OwnSound")[0]!;
  assert.doesNotMatch(picture, /\[busy, setBusy\] = useState/);
});

test("a picture dropped or picked from disk has one tab, however its path is spelled; other files go on to the tables", () => {
  const dropped = picturesOf(["D:\\a\\One.DDS", "D:\\a\\Item.SData", "D:\\a\\two.gif", "D:\\a\\moving.avi"]);
  assert.deepEqual(dropped, { pictures: ["D:\\a\\One.DDS", "D:\\a\\two.gif"], others: ["D:\\a\\Item.SData", "D:\\a\\moving.avi"] });
  assert.equal(pictureKey("D:/a/One.DDS"), pictureKey("d:\\A\\one.dds"));
});

test("a KTX2 texture, a GIF and a cursor open in the picture viewer, from the disk and from a client", () => {
  assert.deepEqual(picturesOf(["D:\\a\\stone.KTX2", "D:\\a\\arrow.cur"]).others, []);
  // A client's file goes by its format id (registry.rs) to the viewer for it (assets.ts).
  const assets = readFileSync(new URL("../../src/features/assets.ts", import.meta.url), "utf8");
  assert.ok(assets.includes('texture: ["legacy-texture", "legacy-cur", "gif", "ktx2"],'));
  const registry = readFileSync(new URL("../../crates/studio-formats/src/registry.rs", import.meta.url), "utf8");
  for (const id of ["gif", "ktx2"]) assert.match(registry, new RegExp(`rule\\("${id}", "[^"]+", C::Texture, S::ReadOnly, &\\["${id}"\\]\\)`), id);
  // The same kinds on both sides: the files Rust opens from disk and the ones the page offers.
  const rust = readFileSync(new URL("../../src-tauri/src/commands/textures.rs", import.meta.url), "utf8");
  const listed = /const PICTURES: \[&str; 9\] = \[([^\]]+)\]/.exec(rust)![1]!.match(/[a-z0-9]+/g);
  const rules = readFileSync(new URL("../../src/features/legacy/ownRules.ts", import.meta.url), "utf8");
  const offered = /export const PICTURE_FILES = \[([^\]]+)\]/.exec(rules)![1]!.match(/[a-z0-9]+/g);
  assert.deepEqual(listed, offered);
});
