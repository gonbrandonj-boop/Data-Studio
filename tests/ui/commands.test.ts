// Find's commands are a list with ids, labels, other words, a scope and a reason when one cannot run
// (src/features/commandRules.ts): no button is guessed from what it says.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { COMMANDS, commandRank, matchCommands, MENUS, menuOf, type At } from "../../src/features/commandRules.ts";

const at = (over: Partial<At> = {}): At => ({ front: "table", client: true, clients: 1, unsaved: 1, details: true, besideWhy: null, two: true, narrow: false, movable: 3, tabs: 5, back: true, forward: true, reopenWhy: null, ...over });
const byId = (id: string) => COMMANDS.find((c) => c.id === id)!;

test("every command has an id of its own, a label, other words, and a handler", () => {
  const ids = COMMANDS.map((c) => c.id);
  assert.equal(new Set(ids).size, ids.length);
  assert.equal(new Set(COMMANDS.map((c) => c.label)).size, COMMANDS.length, "two commands with one label would not say which");
  for (const c of COMMANDS) {
    assert.match(c.id, /^[a-z]+\.[a-z]+$/, c.id);
    assert.ok(c.label.length > 3 && c.synonyms.length > 0, c.id);
    assert.ok(["Studio", "View", "Table", "Client"].includes(c.scope), c.id);
  }
  // The handlers are typed by the ids, so one without a handler does not compile; each id is named there once.
  const run = readFileSync("src/features/commands.ts", "utf8");
  assert.match(run, /const RUN: Record<CommandId, \(\) => unknown> = \{/);
  for (const id of ids) assert.equal(run.split(`"${id}":`).length, 2, id);
});

test("a command is found by a word of its label first, then by the other words it is called by", () => {
  assert.deepEqual(matchCommands("compare", COMMANDS).map((c) => c.id), ["record.pair", "record.values", "view.beside", "layout.compare", "view.one"], "> compare: the labels, then 'end compare'");
  assert.equal(matchCommands("dark", COMMANDS)[0]!.id, "view.theme");
  assert.equal(matchCommands("sql", COMMANDS)[0]!.id, "client.databases");
  assert.equal(matchCommands("unsaved", COMMANDS)[0]!.id, "review.changes");
  assert.equal(matchCommands("open cli", COMMANDS)[0]!.id, "open.client", "every word typed starts a word");
  assert.deepEqual(matchCommands("zzz", COMMANDS), []);
  assert.equal(matchCommands("", COMMANDS).length, COMMANDS.length, "> alone lists them all");
  assert.equal(commandRank({ label: "Reset layout", synonyms: ["panels"] }, "lay"), 0);
  assert.equal(commandRank({ label: "Reset layout", synonyms: ["panels"] }, "pan"), 1);
  assert.equal(commandRank({ label: "Reset layout", synonyms: ["panels"] }, "out"), null, "a word starts with it, it is not just somewhere inside");
});

test("a command that cannot run says why, in words, and one that can says nothing", () => {
  for (const c of COMMANDS) assert.equal(c.why(at()), null, c.id);
  assert.match(byId("review.changes").why(at({ unsaved: 0 }))!, /Nothing is changed/);
  assert.match(byId("view.problems").why(at({ front: "home" }))!, /bring one to the front/);
  assert.match(byId("view.details").why(at({ details: false }))!, /Nothing in front has details/);
  assert.equal(byId("view.beside").why(at({ besideWhy: "The window is too narrow" })), "The window is too narrow");
  assert.match(byId("view.one").why(at({ two: false }))!, /one area already/);
  // One to four areas: the window's width first, then how many documents there are to show.
  assert.equal(byId("view.four").why(at({ movable: 2 })), "Four areas show four documents, and only three are open: open another table, file or model first");
  assert.equal(byId("view.three").why(at({ movable: 0 })), "Three areas show three documents, and nothing else is open that can stand beside this tab: open two more tables, files or models first");
  assert.equal(byId("view.three").why(at({ movable: 2 })), null);
  assert.match(byId("view.rows").why(at({ narrow: true, movable: 5 }))!, /too narrow for two tabs side by side/);
  assert.equal(byId("layout.compare").why(at({ movable: 0 })), byId("view.columns").why(at({ movable: 0 })), "a preset of two areas needs what two areas need");
  assert.equal(byId("layout.edit").why(at({ movable: 0, narrow: true })), null, "a preset of one area always runs");
  assert.match(byId("client.server").why(at({ client: false, clients: 0 }))!, /Open a client first/);
  assert.match(byId("client.server").why(at({ client: false, clients: 3 }))!, /Several clients are open/);
});

test("no command writes or sends by itself, and Find guesses no button from what it says", () => {
  const run = readFileSync("src/features/commands.ts", "utf8");
  assert.doesNotMatch(run, /tableSave|tableSet|saveAll\(|legacyApply|invoke\(/, "what writes is reviewed where it is shown");
  assert.match(run, /if \(why\) return void useApp\.getState\(\)\.toast\("info", `\$\{c\.label\}: \$\{why\}`\);/, "asked again when it is chosen");
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /document\.querySelectorAll<HTMLButtonElement>\("button\[data-find\]"\)/, "only the buttons a page marks");
  assert.doesNotMatch(more, /querySelectorAll<HTMLButtonElement>\("button"\)/);
  assert.match(more, /offers\(saidBy\(b\), false, true\)/, "and never one that takes something away");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /if \(row\.off\) return setTold\(/, "choosing one that cannot run only says why");
  assert.doesNotMatch(find, /onMouseMove=\{\(\) => (?!i !== at && moveTo\(i\)\})/, "a highlight opens nothing");
  assert.match(find, /const moveTo = \(to: number\) => \{\s+chosen\.current = keys\[to\] === undefined \? null : \{ for: q, key: keys\[to\] \};\s+setAt\(to\);\s+\};/, "it only moves the highlight");
});

test("Find asks the open clients for records by kind, shows why each was found, and reads names once behind it", () => {
  const more = readFileSync("src/features/findMore.ts", "utf8");
  assert.match(more, /api\.legacyFindRecords\(a\.id, kinds, keys\.map\(\(k\) => \[k\.target, k\.key\]\), named, read, how\.exact\)/);
  assert.match(more, /filter\(\(a\) => a\.client && /, "old clients only: their own tables name their records");
  assert.match(more, /why: WHY\[hit\.by\]/);
  assert.match(more, /id: several \? `\$\{id\} · \$\{shown\[a\.id\] \?\? nameOf\(a\)\}` : id/, "with several clients open, each record says whose it is");
  assert.match(more, /where: \[shown\[a\.id\] \?\? a\.client\?\.name, a\.client\?\.profile\?\.name, a\.path\]/, "and, under the pointer, the episodes its format is of and its path");
  const find = readFileSync("src/features/Find.tsx", "utf8");
  assert.match(find, /if \(!own\.late \|\| !live\) return;\s+const read = await more\.clientRecords\(scope, text, true, undefined, how\);/, "kept names first, then read once");
  assert.match(find, /if \(live\) setFound\(merged\(read\)\);/, "an answer for text typed over is dropped");
  const rust = readFileSync("src-tauri/src/legacy/find_records.rs", "utf8");
  assert.match(rust, /own\.read\(state\)\s+\} else \{\s+own\.now\(state\)/, "a search reads nothing unless asked to");
  assert.doesNotMatch(rust, /std::fs|File::create|write\(/, "nothing of a search is kept on the disk");
  assert.match(readFileSync("src-tauri/src/lib.rs", "utf8"), /legacy::find_records::legacy_find_records,/);
});

// docs/REDESIGN.md, C1 and C12: the title line's menus are the command list, so a command is in a menu or it is nowhere.
test("every command has its place in a menu, and every menu holds something", () => {
  for (const c of COMMANDS) assert.ok((MENUS as readonly string[]).includes(c.menu), `${c.id} is in no menu`);
  for (const menu of MENUS) assert.ok(menuOf(menu, COMMANDS).length > 0, `${menu} is empty`);
  assert.equal(MENUS.reduce((n, menu) => n + menuOf(menu, COMMANDS).length, 0), COMMANDS.length, "each command is in one menu");
  assert.deepEqual([...MENUS], ["File", "Edit", "View", "Go", "Tools", "Window", "Help"]);
});

test("a menu lists its commands by group, a line between two groups and none above the first", () => {
  const file = menuOf("File", COMMANDS);
  assert.deepEqual(file.map((i) => i.command.id), ["open.client", "open.folder", "open.table", "open.picture", "scene.new", "scene.open", "save.all", "tab.close", "app.exit"]);
  assert.deepEqual(file.map((i) => i.line), [false, false, false, false, false, false, true, true, true]);
  // A group named later in the list still stands where its number puts it.
  const go = menuOf("Go", COMMANDS).map((i) => [i.command.id, i.line]);
  assert.deepEqual(go, [["go.back", false], ["go.forward", false], ["go.home", false], ["go.records", false], ["go.lineup", false], ["file.show", false], ["go.settings", false], ["client.files", true], ["client.server", false], ["client.databases", false]]);
  const mixed = menuOf("Edit", [{ menu: "Edit", group: 2, id: "b" }, { menu: "Edit", id: "a" }, { menu: "File", id: "x" }] as const);
  assert.deepEqual(mixed.map((i) => [i.command.id, i.line]), [["a", false], ["b", true]]);
});

test("the keys a command shows are the keys that run it, and one that is off says why", () => {
  const keys = Object.fromEntries(COMMANDS.flatMap((c) => ("keys" in c ? [[c.id, c.keys]] : [])));
  assert.deepEqual(keys, { "save.all": "Ctrl+Shift+S", "find.open": "Ctrl+K", "quick.open": "Ctrl+E", "go.back": "Alt+Left", "go.forward": "Alt+Right", "go.records": "Ctrl+Alt+D", "view.details": "Ctrl+Alt+B", "view.sidebar": "Ctrl+B", "view.surface": "F11", "view.beside": "Ctrl+\\", "tab.recent": "Ctrl+Tab", "tab.reopen": "Ctrl+Shift+T", "help.keys": "F1", "file.show": "Ctrl+Alt+R", "record.pin": "Alt+R", "record.find": "Ctrl+Shift+F" });
  assert.match(readFileSync("src/features/record/StageStrip.tsx", "utf8"), /if \(!isPinKey\(e\) \|\| e\.defaultPrevented \|\| e\.getModifierState\("AltGraph"\)\) return;[\s\S]*?toggle\.current\(\);/, "Alt+R, in the strip under an item's model");
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /if \(!isKeysKey\(e\)\) return;/, "F1, where no view took it for its own list");
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /if \(!isRecordsKey\(e\) [\s\S]*?void railGo\("records"\);/, "Ctrl+Alt+D");
  const tabKeys = readFileSync("src/components/TabWalk.tsx", "utf8");
  assert.match(tabKeys, /if \(e\.code === "Tab"\) \{[\s\S]*?s\.walkTabs\(e\.shiftKey \? -1 : 1\);/, "Ctrl+Tab, and with Shift the other way");
  assert.match(tabKeys, /if \(e\.code === "KeyT" && e\.shiftKey && !e\.repeat\) \{[\s\S]*?const why = s\.reopenTab\(\);/, "Ctrl+Shift+T");
  assert.equal(byId("tab.reopen").why(at({ reopenWhy: "No tab was closed that can be opened again" })), "No tab was closed that can be opened again");
  assert.match(byId("tab.pin").why(at({ front: "home" }))!, /Home stays first/);
  assert.match(readFileSync("src/components/FindLayer.tsx", "utf8"), /e\.altKey && !e\.ctrlKey && !e\.shiftKey && \(e\.key === "ArrowLeft" \|\| e\.key === "ArrowRight"\)/, "Alt+Left and Alt+Right");
  assert.match(byId("go.back").why(at({ back: false }))!, /nowhere to go back to/);
  assert.match(byId("go.forward").why(at({ forward: false }))!, /nowhere to go forward to/);
  // Each of those keys is listened for where its window lives.
  assert.match(readFileSync("src/components/SaveAll.tsx", "utf8"), /!e\.shiftKey \|\| e\.altKey \|\| e\.key\.toLowerCase\(\) !== "s"/);
  assert.match(readFileSync("src/components/FindLayer.tsx", "utf8"), /e\.key\.toLowerCase\(\) !== "k"/);
  assert.match(readFileSync("src/components/QuickEdit.tsx", "utf8"), /e\.key\.toLowerCase\(\) !== "e"/);
  assert.equal(byId("save.all").why(at({ unsaved: 0 })), "Nothing is unsaved");
  assert.equal(byId("tab.close").why(at({ front: "home" })), "Home stays open");
  assert.equal(byId("tab.next").why(at({ tabs: 1 })), "One tab is open");
});

test("the menu bar draws the command list: a name, its keys, and off with the reason; a choice closes the menu first", () => {
  const bar = readFileSync("src/components/MenuBar.tsx", "utf8");
  assert.match(bar, /import\("\.\.\/features\/commands"\)\.then\(\s*\(\{ commandsFound \}\) => live && setItems\(menuOf\(menu, commandsFound\(""\)\)\)/, "asked as the menu opens, loaded on first use");
  assert.doesNotMatch(bar, /^import \{[^}]*\} from "\.\.\/features\/commands";/m, "only its types at the studio's start");
  assert.match(bar, /aria-disabled=\{c\.off \? true : undefined\}\s+title=\{c\.off \?\? undefined\}/);
  assert.match(bar, /\{c\.keys && <kbd/);
  assert.match(bar, /const run = \(c: CommandFound\) => \{[^}]*close\(false\);\s+void c\.run\(\);/);
  assert.match(bar, /role="menubar" aria-label="Menus"/);
  // A window a command opens is opened by the part that owns it.
  const run = readFileSync("src/features/commands.ts", "utf8");
  for (const what of ["saveAll", "find", "quick", "updates", "feature", "bug", "about"]) assert.match(run, new RegExp(`askShell\\("${what}"\\)`), what);
  for (const [file, what] of [["src/components/SaveAll.tsx", "saveAll"], ["src/components/FindLayer.tsx", "find"], ["src/components/QuickEdit.tsx", "quick"], ["src/components/Shell.tsx", "updates"], ["src/components/Shell.tsx", "about"], ["src/features/Welcome.tsx", "sdata"], ["src/features/Welcome.tsx", "fromWindows"]] as const)
    assert.match(readFileSync(file, "utf8"), new RegExp(`useShellAsked\\("${what}"`), `${file} opens ${what}`);
});

// docs/REDESIGN.md, C14: where a save writes is said in the frame, in the status line's own words. Direction D v31
// has its write indicator at the right end of the bottom bar, so it stands there, at every width of the window (in the
// title line it gave way in a narrow one).
test("the frame names where a save of the document in front writes", () => {
  const line = readFileSync("src/components/frame/WriteTarget.tsx", "utf8");
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /<footer className="studio-status[^]*?<WriteTarget follow=\{follow\} \/>\s+<\/div>\s+<\/footer>/, "the bottom bar's last word");
  assert.match(line, /onClick=\{\(\) => follow\(to\.go, id\)\}/, "a press goes to where the place is set");
  assert.match(line, /writeTarget\(\{ title: table\.title, file: table\.file, editable: table\.editable, why: table\.readOnlyReason \}/);
  assert.match(line, /pageTarget\(page, \{ name: client\.name, folder: client\.folder \}\)/, "a client's page and its files say it too");
  assert.match(line, /\{Mark && <Mark size=\{12\} aria-hidden className="shrink-0" \/>\}\s+\{to\.text\}/, "a mark and the words, never colour alone");
  assert.match(readFileSync("src/components/statusRules.ts", "utf8"), /if \(facts\.table\) out\.push\(writeTarget\(facts\.table, client\)\);/);
  assert.match(readFileSync("src/App.tsx", "utf8"), /<TitleLine details=\{details\} \/>\s+<div className="flex min-h-0 flex-1">[^<]*(\{\/\*[^]*?\*\/\}\s*)?<div className=\{max \? "hidden" : "contents"\}>\s+<Sidebar \/>/);
});

// docs/REDESIGN.md, C7: the document in front takes the window; what steps aside stays as it was.
test("F11 gives the editing surface the window and gives the panels back; nothing is unmounted for it", async () => {
  const { isSurfaceKey, toggleSurface, useSurface } = await import("../../src/components/surface.ts");
  const key = (over = {}) => ({ key: "F11", ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, repeat: false, ...over });
  assert.equal(isSurfaceKey(key()), true);
  for (const not of [{ ctrlKey: true }, { altKey: true }, { shiftKey: true }, { repeat: true }, { key: "F10" }]) assert.equal(isSurfaceKey(key(not)), false, JSON.stringify(not));
  assert.equal(useSurface.getState().max, false);
  toggleSurface();
  assert.equal(useSurface.getState().max, true);
  toggleSurface();
  assert.equal(useSurface.getState().max, false);
  const app = readFileSync("src/App.tsx", "utf8");
  assert.match(app, /<div className=\{max \? "hidden" : "contents"\}>\s+<Sidebar \/>/, "the sidebar is hidden, not removed: its windows and keys stay");
  assert.match(app, /<div className=\{max \? "hidden" : "contents"\}>\s+<StatusLine \/>/, "the status line is hidden in place");
  assert.match(app, /const beside = drawer && !max && wide;/);
  assert.match(app, /<Workspace beside=\{beside \|\| reviewBeside\} \/>/);
  const line = readFileSync("src/components/TitleLine.tsx", "utf8");
  assert.match(line, /if \(!isSurfaceKey\(e\) \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;/);
  assert.match(line, /label="Bring the sidebar and the panels back \(F11\)"/, "a way back that is on the screen");
});

// The independent review of 2026-12-22, findings 1 and 3: a client's page and a file's page said nowhere what writes.
test("a client's page and a file of it say what writes into the client, before anything is written", async () => {
  const { pageTarget } = await import("../../src/components/statusRules.ts");
  const page = pageTarget("archive", { name: "EP5" });
  assert.equal(page.text, "Save on this page writes into EP5");
  assert.equal(page.tone, "warn");
  assert.match(page.title, /Save there, and nothing else, writes them into the client's own files; it asks first/);
  assert.match(pageTarget("archive", { name: "Out", folder: true }).title, /writes them into the folder;/);
  const file = pageTarget("file", { name: "EP5" });
  assert.equal(file.text, "EP5 is written only by Save on its page");
  assert.equal(file.tone, "plain");
  assert.equal(file.go, "changes", "the mark goes to the list that is saved");
  // What the words rest on: the change list's Save is the one writer, and it asks first.
  const changes = readFileSync("src/features/legacy/ClientChanges.tsx", "utf8");
  assert.match(changes, /and Save, which alone writes into the client/);
  assert.match(changes, /askConfirm\(\{ title: `Save the changes into the \$\{extracted \? "folder" : "client"\}\?`/);
});

// C14: a 3D scene has a save of its own, and the bottom bar said nothing of where it goes.
test("a 3D scene says where its save goes before anything is saved: its project file, or that it is asked", async () => {
  const { sceneTarget } = await import("../../src/components/statusRules.ts");
  const none = sceneTarget("Scene 1", null);
  assert.equal(none.text, "In no file yet: Save asks where");
  assert.equal(none.tone, "unknown");
  assert.match(none.title, /nothing is written before that/);
  const kept = sceneTarget("Blade", "C:\\work\\models\\blade.shmodel");
  assert.equal(kept.text, "Save writes blade.shmodel");
  assert.equal(kept.tone, "warn", "a file on the disk is written: marked as the table's own file is");
  assert.match(kept.title, /C:\\work\\models\\blade\.shmodel/, "the whole path, in the tip");
  assert.equal(sceneTarget("Blade", "/home/me/blade.shmodel").text, "Save writes blade.shmodel");
  assert.equal(kept.go, "here", "its file is set on the scene's own page");
  assert.equal(kept.keep, true, "it stays in a narrow window");
  // The words rest on these: the tab holds the file the scene's own view names, and a press goes nowhere.
  const actions = readFileSync("src/features/legacy/scene/actions.ts", "utf8");
  assert.match(actions, /kind: "scene", title: view\.title, scene: \{ docId: view\.docId, file: view\.file \}/, "from the moment the tab opens");
  assert.match(actions, /\(tab\.scene\?\.file \?\? null\) !== view\.file/, "and after a save to a new file");
  const line = readFileSync("src/components/frame/WriteTarget.tsx", "utf8");
  assert.match(line, /tab\.kind === "scene" && tab\.scene\s+\? sceneTarget\(tab\.title, tab\.scene\.file \?\? null\)/);
  assert.match(line, /if \(to\.go === "here"\)\s+return \(\s+<span title=\{to\.title\}/, "words, not a button that does nothing");
  assert.match(readFileSync("src/components/Shell.tsx", "utf8"), /export function follow\(go: Go, id: number \| null, tab\?: string\): void \{\s+if \(go === "here"\) return;/);
});

// The independent review of 2026-12-22, finding 16: a menu did not say which of its switches were on.
test("a command that switches something says whether it is on, and its menu line is a checkbox", () => {
  const state = readFileSync("src/features/commandState.ts", "utf8");
  for (const id of ["view.details", "view.surface", "view.output", "view.jobs"]) assert.match(state, new RegExp(`const ON:[^]*?"${id.replace(".", "\\.")}":`), id);
  assert.match(readFileSync("src/features/commands.ts", "utf8"), /on: isOn\(c\.id\),/);
  const bar = readFileSync("src/components/MenuBar.tsx", "utf8");
  assert.match(bar, /role=\{c\.on === null \? "menuitem" : "menuitemcheckbox"\}\s+aria-checked=\{c\.on \?\? undefined\}/);
  assert.match(bar, /\{c\.on && <Check size=\{13\} aria-hidden \/>\}/);
  assert.doesNotMatch(bar, /\[role=menu\] \[role=menuitem\]"/, "the arrow keys reach a checkbox line too");
});
