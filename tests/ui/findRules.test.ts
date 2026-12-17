import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { parseAst } from "vite";
import { nameQuery, numberedRow, offers, rankFiles, TAKES_AWAY, type FileHit } from "../../src/features/findRules.ts";

const file = (name: string, index: number): FileHit => ({ name, index, archiveId: 1, folder: "", formatId: "unknown" });

test("a file with the whole name comes first, then one that starts with it, holds it, or has it in its folder", () => {
  const all = [file("sword\\a.dds", 1), file("tex\\longsword.dds", 2), file("tex\\swords.dds", 3), file("tex\\Sword.dds", 4)];
  assert.deepEqual(rankFiles(all, "SWORD").map((f) => f.index), [4, 3, 2, 1]);
  assert.equal(rankFiles(all, "swords.dds")[0]!.index, 3);
});

test("a number asks for the row by its key, an item by its ItemID, and a row without a key by its place", () => {
  assert.deepEqual(numberedRow({ by: "uniqueKey", field: "key" }, "0042", false), { field: "key", key: "42" });
  assert.deepEqual(numberedRow({ by: "uniqueKey", field: "key" }, "1042", true), { field: "key", key: String((1 << 8) | 42) });
  assert.equal(numberedRow({ by: "uniqueKey", field: "key" }, "1256", true), null, "no item has type id 256");
  assert.deepEqual(numberedRow({ by: "position" }, "7", false), { row: 7 });
  assert.deepEqual(numberedRow({ by: "together", fields: ["map"] }, "7", false), { field: "map", key: "7" });
  for (const identity of [{ by: "together", fields: ["a", "b"] }, { by: "free" }, { by: "firstMatchText", field: "name" }] as const) assert.equal(numberedRow(identity as never, "7", false), null);
});

test("a name is asked for as plain words, whatever signs are in it", () => {
  assert.equal(nameQuery("long sword"), '"long sword"');
  assert.equal(nameQuery('level>1, "x"'), '"level>1, ""x"""');
  for (const q of ["a", "", "1042"]) assert.equal(nameQuery(q), null, "too short, or a number");
});

test("a button that takes something away is no command", () => {
  for (const name of ["Delete", "Discard all", "Revert working copy", "Close project", "Put back a.dds", "Take over", "Set aside", "Wipe", "Remove this list", "Undo (Ctrl+Z)", "Clean test files"]) assert.match(name, TAKES_AWAY);
  for (const name of ["Drops", "Save all", "Open a file", "Closed maps", "Used by", "Takeoff", "Put map 3 in the view"]) assert.doesNotMatch(name, TAKES_AWAY);
});

test("Find offers a button only when it opens something or is marked, never work that starts at once", () => {
  for (const says of ["Send names", "Apply my waiting edits", "Apply entries", "Save both", "Save layout", "Rebuild", "Build anyway", "Saving…", "Sending ...", "Redo (Ctrl+Y)"]) assert.ok(!offers(says, false, false), says);
  assert.ok(offers("Open a file…", false, false) && offers("Format", true, false) && offers("Drops", false, true));
  for (const says of ["Undo (Ctrl+Z)", "Take back…", "Remove…"]) assert.ok(!offers(says, true, true), says);
});

interface Node extends Record<string, unknown> { type: string; start: number; end: number }

/** The words a label can say: its texts, and those of every way its code can go. `${}` is a name of data. */
function wordsIn(node: unknown): string[] {
  if (Array.isArray(node)) return node.flatMap(wordsIn);
  if (typeof node !== "object" || node === null) return [];
  const n = node as Node;
  if (n.type === "JSXText") return [(n["value"] as string).replace(/\s+/g, " ").trim()].filter(Boolean);
  if (n.type === "Literal") return typeof n["value"] === "string" ? [n["value"]] : [];
  if (n.type === "TemplateLiteral") return [(n["quasis"] as { value: { cooked: string } }[]).map((q) => q.value.cooked).join("${}")];
  if (n.type === "ConditionalExpression") return wordsIn([n["consequent"], n["alternate"]]);
  if (n.type === "JSXElement") return wordsIn(n["children"]);
  if (n.type === "LogicalExpression") return wordsIn(n["operator"] === "&&" ? n["right"] : [n["left"], n["right"]]);
  return Object.values(n).flatMap(wordsIn);
}

/** Every button of the source that Find offers while it shows: its file, and the words it can say. */
function offered(file: string): string[] {
  const text = readFileSync(file, "utf8");
  const out: string[] = [];
  const visit = (node: unknown): void => {
    if (Array.isArray(node)) return node.forEach(visit);
    if (typeof node !== "object" || node === null) return;
    const n = node as Node;
    const tag = n.type === "JSXElement" ? (n["openingElement"] as Node) : null;
    if (tag && /button$/i.test(text.slice((tag["name"] as Node).start, (tag["name"] as Node).end))) {
      const at = new Map((tag["attributes"] as Node[]).filter((a) => a.type === "JSXAttribute").map((a) => [text.slice((a["name"] as Node).start, (a["name"] as Node).end), a["value"]]));
      const says = wordsIn(at.get("aria-label") ?? at.get("label") ?? n["children"]);
      const [popup, marked] = [at.has("aria-haspopup"), at.has("data-find")];
      const can = says.filter((w) => offers(w, popup, marked));
      if (can.length || ((popup || marked) && !says.length)) out.push(`${file.replaceAll("\\", "/").replace("src/", "")}: ${can.join(" | ") || "(a name of data)"}`);
    }
    Object.values(n).forEach(visit);
  };
  visit(parseAst(text, { lang: "tsx" }, file));
  return out;
}

test("every button Find offers is listed in findButtons.txt: a new one that sends or writes at once must not be there", () => {
  const sources = readdirSync("src", { recursive: true }).map((f) => join("src", String(f))).filter((f) => f.endsWith(".tsx"));
  const found = [...new Set(sources.flatMap(offered))].sort();
  assert.deepEqual(found, readFileSync("tests/ui/findButtons.txt", "utf8").trimEnd().split("\n"));
});

test("Find says that there is more when it left names out or did not look at every row", () => {
  assert.match(readFileSync("src/features/findMore.ts", "utf8"), /more: head\.matched > head\.rows\.length/);
  assert.match(readFileSync("src/features/findMore.ts", "utf8"), /more: found\.length > MOST_NAMED \|\| all\.some/);
  assert.match(readFileSync("src/features/Find.tsx", "utf8"), /names\?\.more\s*\? "Only the first matches are shown/);
});
