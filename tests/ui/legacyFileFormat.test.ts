import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { menuEntries } from "../../src/features/table/formatWords.ts";
import { changedText, FILE_WORDS, hasForms } from "../../src/features/legacy/fileFormatWords.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a clip, an effect and a .3DC have the Format button; a .3DE, a .3DO and a picture do not", () => {
  for (const name of ["a.ANI", "Effect\\a.eft", "a.Seff", "a.3DC"]) assert.ok(hasForms(name), name);
  for (const name of ["a.3DE", "a.3DO", "a.dds", "ani", "a.ani.txt"]) assert.ok(!hasForms(name), name);
});

test("the menu and the message speak of the file and the change list", () => {
  const item = { id: "EF3", label: "Effect (.EFT, EF3)", note: null, current: false, how: "here", several: false, reason: null } as const;
  assert.deepEqual(menuEntries([{ ...item, current: true }, item], FILE_WORDS).map((e) => e.note), ["This file's format", FILE_WORDS.here]);
  const plain = changedText("a.EFT", "Effect (.EFT, EF2)", { filled: [], notes: [] });
  assert.match(plain, /^a\.EFT is now Effect \(\.EFT, EF2\), as one change in the client's change list/);
  assert.doesNotMatch(plain, /Filled in/);
  // Nothing is asked about what is only filled in, so the message names it, and how the client plays the file.
  const filled = changedText("a.EFT", "Effect (.EFT, EF3)", { filled: ["Both EF3 words, as 0: 2 records"], notes: ["A note."] });
  assert.match(filled, /Filled in: Both EF3 words, as 0: 2 records\. A note\.$/);
});

test("the commands send the keys the Rust side takes, and are registered", () => {
  const ui = read("src/features/legacy/FileFormat.tsx");
  const rust = read("src-tauri/src/legacy/file_format.rs");
  const lib = read("src-tauri/src/lib.rs");
  for (const [command, keys] of [
    ["file_format_menu", ["archiveId", "entry"]],
    ["file_format_switch", ["archiveId", "seen", "entry", "target", "base"]],
    ["file_format_lacking", ["archiveId", "seen", "entry", "target"]],
  ] as const) {
    const call = new RegExp(`\\("${command}", \\{ (.*?) \\}\\)`).exec(ui)?.[1] ?? "";
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of keys) {
      assert.match(call, new RegExp(`\\b${key}\\b`));
      assert.match(params, new RegExp(`\\b${key.replace(/[A-Z]/g, (c) => `_${c.toLowerCase()}`)}: `));
    }
    assert.match(lib, new RegExp(`legacy::file_format::${command},`));
  }
});

test("the change never waits for the look at which forms the client has", () => {
  const ui = read("src/features/legacy/FileFormat.tsx");
  assert.match(ui, /void invoke<string \| null>\("file_format_lacking"/);
  assert.equal(ui.match(/file_format_lacking/g)?.length, 1);
});

test("a mesh shown as another kind than its path's has no Format button: the form is the file's own", () => {
  assert.match(read("src/features/legacy/MeshFile.tsx"), /reader === byPath && <FormatButton/);
});
