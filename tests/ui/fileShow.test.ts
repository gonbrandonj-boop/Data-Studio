// "Show in Files": the file's name in a record's head is a button into its client's files (Direction D v31).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileNameOf, foldersOf, isFileShowKey, showWhy } from "../../src/features/table/fileShow.ts";
import { findFolder } from "../../src/features/legacy/changes.ts";
import { COMMANDS } from "../../src/features/commandRules.ts";

const key = (more: Partial<Parameters<typeof isFileShowKey>[0]>) => ({ ctrlKey: true, altKey: true, shiftKey: false, metaKey: false, isComposing: false, repeat: false, key: "r", code: "KeyR", ...more });

test("a table's file is named without its folders, and its folders lead the Files page to it", () => {
  assert.equal(fileNameOf("Item\\Item.SData"), "Item.SData");
  assert.equal(fileNameOf("Monster.SData"), "Monster.SData");
  assert.deepEqual(foldersOf("Item\\Item.SData"), ["Item"]);
  assert.deepEqual(foldersOf("Character/Human/3DC/a.3DC"), ["Character", "Human", "3DC"]);
  assert.deepEqual(foldersOf("Monster.SData"), [], "a file at the top is in the top folder");
  // As the Files page finds a folder: by its names from the top down, the game's own folding of letters included.
  const nodes = [{ parent: null, name: "Data" }, { parent: 0, name: "item" }, { parent: 0, name: "World" }, { parent: 1, name: "3DO" }].map((n) => ({ ...n, nameBytes: null })) as Parameters<typeof findFolder>[0];
  assert.equal(findFolder(nodes, ["", ...foldersOf("Item\\Item.SData")]), 1);
  assert.equal(findFolder(nodes, ["", ...foldersOf("Item\\3DO\\01001.3DO")]), 3);
  assert.equal(findFolder(nodes, ["", ...foldersOf("Monster.SData")]), 0);
});

test("it says why a table's file cannot be shown, and asks nothing then", () => {
  assert.equal(showWhy(3, true), null);
  assert.match(showWhy(0, false)!, /a file of its own on your disk/);
  assert.match(showWhy(3, false)!, /client's own tab is closed/);
  const go = readFileSync("src/components/frame/railGo.ts", "utf8");
  assert.match(go, /if \(why\) return why;\s+const asked = \{ id: info\.archiveId, entry: info\.entry, names: foldersOf\(info\.title\) \};\s+useFileAsk\.setState\(\{ asked \}\);\s+toPage\(s, info\.archiveId, null\);/);
});

test("one command behind the button, the menu and Ctrl+Alt+R; AltGr and typing are left alone", () => {
  const c = COMMANDS.find((x) => x.id === "file.show")!;
  assert.deepEqual([c.scope, c.menu, "keys" in c && c.keys], ["Table", "Go", "Ctrl+Alt+R"]);
  assert.equal(isFileShowKey(key({})), true);
  assert.equal(isFileShowKey(key({ key: "к", code: "KeyR" })), true, "by the key's place on another layout");
  for (const off of [{ altKey: false }, { ctrlKey: false }, { shiftKey: true }, { repeat: true }, { isComposing: true }, { key: "d", code: "KeyD" }]) assert.equal(isFileShowKey(key(off)), false, JSON.stringify(off));
  const shell = readFileSync("src/components/Shell.tsx", "utf8");
  assert.match(shell, /if \(!isFileShowKey\(e\) \|\| e\.defaultPrevented \|\| e\.getModifierState\("AltGraph"\) \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;\s+if \(e\.target instanceof Element && e\.target\.closest\("input, textarea, select, \[contenteditable\]"\)\) return;\s+e\.preventDefault\(\);\s+void runCommand\("file\.show"\);/);
  const head = readFileSync("src/features/table/RecordCentre.tsx", "utf8");
  assert.match(head, /data-file-show aria-keyshortcuts="Control\+Alt\+R" title=\{`Show \$\{info\.title\} in the client's Files \(Ctrl\+Alt\+R\)`\} onClick=\{\(\) => void runCommand\("file\.show"\)\}/);
  assert.match(head, /info\.archiveId !== 0 \? \(/, "a file of no client is its name alone");
});

test("the Files page answers: the folder, the file selected there, and a word when it is not there", () => {
  const tree = readFileSync("src/features/legacy/ClientTree.tsx", "utf8");
  assert.match(tree, /if \(!nodes \|\| treeSha !== sha\) return;\s+useFileAsk\.setState\(\{ asked: null \}\);/, "it waits for the tree, then the ask is taken once");
  assert.match(tree, /const to = findFolder\(nodes, \["", \.\.\.fileAsked\.names\]\);[\s\S]{0,420}setTypeFilter\(null\);\s+setFolder\(to\);\s+setRevealed\(\(n\) => n \+ 1\);/, "no filter hides it; the folder already shown selects it all the same");
  assert.match(tree, /if \(at < 0\) return void \(target\.miss && toast\("warn", target\.miss\)\);/);
});

test("Show in Files ends where it cannot be answered, leaves Details of nothing else, and gives the list the keyboard", () => {
  const tree = readFileSync("src/features/legacy/ClientTree.tsx", "utf8");
  assert.match(tree, /if \(target\.folder !== undefined && target\.folder !== folder\) return void \(reveal\.current = null\);/, "another folder opened meanwhile: no longer asked");
  assert.match(tree, /if \(target\.focus\) el\?\.focus\(\{ preventScroll: true \}\);/);
  assert.match(tree, /if \(error && \(!nodes \|\| treeSha !== sha\)\) \{\s+useFileAsk\.setState\(\{ asked: null \}\);\s+return void toast\("warn", `The table's file is not shown:/);
  assert.match(tree, /setInspector\(null\); \/\/ Details is of what is selected/);
  const go = readFileSync("src/components/frame/railGo.ts", "utf8");
  assert.match(go, /if \(now\.activeTab !== tab\) \(useFileAsk\.setState\(\{ asked: null \}\), stop\(\)\);/, "an ask left unanswered ends when another tab comes to the front");
  assert.match(readFileSync("src/features/table/RecordCentre.tsx", "utf8"), /aria-label=\{`Show \$\{fileNameOf\(info\.title\)\} in the client's Files`\}/);
});
