// Small rules of the old-client screens. The screens reach React and Tauri, so their wiring
// is read, not run; the pure parts (an old client's tab title) are run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { assetTitle } from "../../src/features/legacy/clients.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("an old client's table tab names its client; any other keeps its own title", () => {
  assert.equal(assetTitle("EP8", "Item.SData"), "EP8 · Item.SData");
  const app = read("src/stores/app.ts");
  assert.match(app, /const client = info\.file \? undefined : archives\[info\.archiveId\]\?\.client\?\.name;/);
  assert.match(app, /: client \? assetTitle\(client, name\) : name\);/);
});

test("the hex view's lines are eight bytes, so the text column fits", () => {
  const inspector = read("src/features/Inspector.tsx");
  assert.match(inspector, /off \+= 8\)/);
  assert.match(inspector, /lines\.push\(`\$\{off\.toString\(16\)\.padStart\(4, "0"\)\} \$\{hex\} \$\{ascii\}`\);/);
});

test("a drop links no client while a form is open or a value is typed", () => {
  // The same rule, in tree.ts's dropRoute and tested there (legacyStartup).
  assert.match(read("src/features/legacy/actions.ts"), /= dropRoute\(paths, frontClient\(\), inUse\(\)\);/);
  assert.match(read("src/features/legacy/tree.ts"), /view: clients\.length \|\| busy \? null : front/);
});

test("an unreadable folder below the server's Data is named, not a failed listing", () => {
  assert.match(read("src/features/legacy/ServerTree.tsx"), /list\.unread\.length > 0 && \(\s*<Banner tone="warn" title="Folders that could not be read">/);
  assert.match(read("src-tauri/src/legacy/server.rs"), /Err\(e\) if at\.is_empty\(\) => return Err\(io\(&dir, e\)\),/);
});

test("on a live game's PC a server file's Save is refused at once, not asked about first", () => {
  const editor = read("src/features/legacy/TextEditor.tsx");
  assert.match(editor, /if \(!server\) return ask\(\);\s*\/\/ [^\n]*\n\s*void api\.prefsGet\(\)\.then\(\(p\) => \(p\.liveGamePc \? toast\("error", liveRefusal\(file\.name\), "message"\) : ask\(\)\), ask\);/);
  assert.match(editor, /saves into the old server's Data folder are refused\. What you typed is still here\./);
});

test("a mesh page's keys are its own, and Read as can always be changed", () => {
  const model = read("src/features/legacy/LegacyModel.tsx");
  assert.match(model, /e\.key\.toLowerCase\(\) === "i" && forView\(e\.target, pane\.current\)/);
  assert.match(model, /!forView\(e\.target, page\.current\) \|\|/);
  assert.match(model, /<option value="" disabled>\s*Choose…\s*<\/option>/);
});
