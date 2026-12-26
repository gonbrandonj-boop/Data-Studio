// F1 outside a table lists the studio's keys, and Properties finds any of a row's values
// (docs/REDESIGN.md C13 and C8; src/components/studioKeys.ts, src/features/drawer/rules.ts).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { menuKey } from "../../src/components/menuKey.ts";
import { OTHER_KEYS, isKeysKey, keysFound, studioKeys } from "../../src/components/studioKeys.ts";
import { COMMANDS, MENUS } from "../../src/features/commandRules.ts";
import { fieldsFound } from "../../src/features/drawer/rules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const press = (key: string, more: Partial<{ ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean; isComposing: boolean; repeat: boolean }> = {}) => ({ key, code: key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, isComposing: false, repeat: false, ...more });

test("the list holds every command that has a key, under its menu, and no key twice", () => {
  const groups = studioKeys(COMMANDS, MENUS);
  const withKeys = COMMANDS.filter((c) => "keys" in c && c.keys);
  const listed = groups.filter((g) => g.group !== "Everywhere").flatMap((g) => g.items);
  assert.equal(listed.length, withKeys.length);
  for (const c of withKeys) assert.ok(groups.find((g) => g.group === c.menu)?.items.some((s) => s.does === c.label && "keys" in c && s.keys === c.keys), c.id);
  assert.deepEqual(groups.map((g) => g.group).filter((g) => g !== "Everywhere"), MENUS.filter((m) => withKeys.some((c) => c.menu === m)), "in the menus' order");
  assert.deepEqual(groups.at(-1), { group: "Everywhere", items: [...OTHER_KEYS] });
  const all = groups.flatMap((g) => g.items.map((s) => s.keys));
  assert.equal(new Set(all).size, all.length, "one key, one line");
  assert.ok(all.includes("F1"), "the list names its own key");
});

test("the list is filtered by a key, by what it does or by its menu", () => {
  const groups = studioKeys(COMMANDS, MENUS);
  assert.deepEqual(keysFound(groups, "ctrl+k").flatMap((g) => g.items.map((s) => s.keys)), ["Ctrl+K"]);
  assert.ok(keysFound(groups, "details").some((g) => g.items.some((s) => s.keys === "Ctrl+Alt+B")));
  assert.deepEqual(keysFound(groups, "no such thing"), []);
  assert.equal(keysFound(groups, "  ").length, groups.length);
});

test("F1 by itself asks for the list, and a view that took the key keeps it", () => {
  assert.equal(isKeysKey(press("F1")), true);
  for (const more of [{ ctrlKey: true }, { altKey: true }, { shiftKey: true }, { repeat: true }, { isComposing: true }]) assert.equal(isKeysKey(press("F1", more)), false, JSON.stringify(more));
  assert.equal(isKeysKey(press("F2")), false);
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /if \(!isKeysKey\(e\)\) return;\s+setTimeout\(\(\) => \{\s+if \(e\.defaultPrevented \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;\s+setDialog\("shortcuts"\);/, "asked after the table and the map had the press; never over a window that is open");
  assert.match(read("src/features/commands.ts"), /"help\.keys": \(\) => askShell\("shortcuts"\),/);
  assert.match(read("src/components/KeysOfStudio.tsx"), /keysFound\(studioKeys\(COMMANDS, MENUS\), query\)/, "the keys are written once, in the command list");
});

test("a button of the frame that runs a command names the command's own key in its tip", () => {
  // The tip is written where the button is; this holds it to the command list, so a key changed there is not left wrong here.
  const tips: [file: string, id: string][] = [
    ["src/components/FindLayer.tsx", "find.open"],
    ["src/components/QuickEdit.tsx", "quick.open"],
    ["src/components/SaveAll.tsx", "save.all"],
    ["src/components/Shell.tsx", "view.details"],
    ["src/components/TitleLine.tsx", "go.back"],
    ["src/components/TitleLine.tsx", "go.forward"],
    ["src/components/TitleLine.tsx", "view.surface"],
  ];
  for (const [file, id] of tips) {
    const command = COMMANDS.find((c) => c.id === id);
    assert.ok(command && "keys" in command, id);
    assert.ok(read(file).includes(`(${command.keys})`), `${file} names ${command.keys} for ${id}`);
  }
});

test("F10, or Alt pressed and let go by itself, asks for the menus; Alt with anything else does not", () => {
  const ev = (type: string, key: string, more: Partial<{ ctrlKey: boolean; shiftKey: boolean; altKey: boolean; metaKey: boolean; repeat: boolean; isComposing: boolean }> = {}) => ({ type, key, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, repeat: false, isComposing: false, ...more });
  /** Feeds the events in turn; true when any of them asks for the menus. */
  const asks = (...events: ReturnType<typeof ev>[]) => {
    let alone = false, open = false;
    for (const e of events) {
      const got = menuKey(alone, e);
      alone = got.alone;
      open ||= got.open;
    }
    return open;
  };
  assert.equal(asks(ev("keydown", "Alt", { altKey: true }), ev("keyup", "Alt")), true);
  assert.equal(asks(ev("keydown", "Alt", { altKey: true }), ev("keydown", "Alt", { altKey: true, repeat: true }), ev("keyup", "Alt")), true, "held a while");
  assert.equal(asks(ev("keydown", "Alt", { altKey: true }), ev("keydown", "ArrowLeft", { altKey: true }), ev("keyup", "ArrowLeft", { altKey: true }), ev("keyup", "Alt")), false, "Alt+Left goes back, and opens nothing");
  assert.equal(asks(ev("keydown", "Alt", { altKey: true }), ev("keydown", ".", { altKey: true }), ev("keyup", "Alt")), false, "Alt+. is the row's menu");
  assert.equal(asks(ev("keydown", "Control", { ctrlKey: true }), ev("keydown", "Alt", { ctrlKey: true, altKey: true }), ev("keyup", "Alt", { ctrlKey: true })), false, "Ctrl+Alt is another chord's start");
  assert.equal(asks(ev("keydown", "AltGraph", { ctrlKey: true, altKey: true }), ev("keyup", "AltGraph")), false, "AltGr types a character");
  assert.equal(asks(ev("keydown", "Alt", { altKey: true, shiftKey: true }), ev("keyup", "Alt", { shiftKey: true })), false, "Shift+Alt switches the keyboard's language");
  assert.equal(asks(ev("keyup", "Alt")), false, "Alt let go without having gone down here (the window just got the keyboard)");
  assert.equal(asks(ev("keydown", "Alt", { altKey: true, isComposing: true }), ev("keyup", "Alt")), false);
  assert.equal(asks(ev("keydown", "F10")), true);
  assert.equal(asks(ev("keydown", "F10", { shiftKey: true })), false, "Shift+F10 is the menu of what is selected");
  assert.equal(asks(ev("keydown", "F10", { repeat: true })), false);
  assert.equal(menuKey(true, ev("keydown", "a")).alone, false);
  const bar = read("src/components/MenuBar.tsx");
  assert.match(bar, /if \(document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\) \|\| valueBeingEdited\(s\.pending\) \|\| \(front && isMapTab\(front, s\.tables\)\)\) return;/, "an open window, a value being typed and the 3D map keep those keys");
  assert.match(bar, /window\.addEventListener\("pointerdown", drop, true\);\s+window\.addEventListener\("wheel", drop, \{ capture: true, passive: true \}\);\s+window\.addEventListener\("blur", drop\);/, "Alt with a drag or the wheel opens nothing");
  assert.match(bar, /if \(isOpen\.current\) return close\(true\);/, "the same key closes them, and the keyboard goes back");
});

test("Properties finds a value of the row by the column's name, its key, the value or the name read for it", () => {
  const col = (key: string, title: string | null, kind = "integer") => ({ key, title, kind }) as never;
  const columns = [col("key", "Key"), col("attack", "Attack"), col("record2a", null), col("drops", "Drops", "list"), col("model", "Model")];
  const cells = [{ text: "257", label: null }, { text: "19", label: null }, { text: "7", label: null }, { text: "", label: null }, { text: "33", label: "Wolf" }];
  assert.deepEqual(fieldsFound(columns, cells, "attack"), [1]);
  assert.deepEqual(fieldsFound(columns, cells, "RECORD2A"), [2], "a column without a title is found by its key");
  assert.deepEqual(fieldsFound(columns, cells, "wolf"), [4], "by the name the table read for the number");
  assert.deepEqual(fieldsFound(columns, cells, "7"), [0, 2], "by what it holds, in the columns' order");
  assert.deepEqual(fieldsFound(columns, cells, "model 33"), [4], "every word");
  assert.deepEqual(fieldsFound(columns, cells, "drops"), [], "a list is no value of the row");
  assert.deepEqual(fieldsFound(columns, cells, "   "), [], "nothing typed asks for nothing");
  assert.deepEqual(fieldsFound(columns, [cells[0], undefined, cells[2]], "attack"), [], "a value not read is not found");
  const panel = read("src/features/drawer/PropertiesPanel.tsx");
  assert.match(panel, /query \? fieldsFound\(selection\.columns, row\.cells, query\) : firstFields\(selection\.columns, selection\.identityField, FIELDS\)/);
  assert.match(panel, /aria-label="Find one of this row's values by its name or by what it holds"/);
});
