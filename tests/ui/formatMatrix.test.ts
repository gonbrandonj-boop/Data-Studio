// docs/FORMAT_MATRIX.md says what the studio reads and writes, and where: this keeps the "where" true. Every source
// path a row names exists, and every test a row names by its name is a test in the code. It says nothing of whether
// a tier is right: that is each row's own test, and the game.
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { test } from "node:test";

const root = new URL("../../", import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1");
const matrix = readFileSync(`${root}docs/FORMAT_MATRIX.md`, "utf8");

/** Every `code` piece of the table rows. */
const named = [...new Set(matrix.split("\n").filter((l) => l.startsWith("|")).flatMap((l) => [...l.matchAll(/`([^`]+)`/g)].map((m) => m[1]!)))];

/** A path the table writes from a crate's name, the docs or the app, as a place under the repository; null: not one. */
function placeOf(token: string): string | null {
  const path = token.replace(/:\d+(-\d+)?$/, "");
  if (path.includes("...") || /\s/.test(path)) return null;
  if (/^studio-[a-z]+\//.test(path)) return `crates/${path}`;
  return /^(docs|src-tauri|src|crates|tests)\//.test(path) ? path : null;
}

/** Whether `place` is there; a `*` stands for any run of characters in the last part of the path. */
function isThere(place: string): boolean {
  if (!place.includes("*")) return existsSync(`${root}${place}`);
  const at = place.lastIndexOf("/");
  const [dir, last] = [place.slice(0, at), place.slice(at + 1)];
  if (dir.includes("*") || !existsSync(`${root}${dir}`)) return false;
  const shape = new RegExp(`^${last.split("*").map((p) => p.replace(/[.+?^${}()|[\]\\]/g, "\\$&")).join(".*")}$`);
  return readdirSync(`${root}${dir}`).some((name) => shape.test(name));
}

const rustFiles = (dir: string): string[] =>
  readdirSync(dir).flatMap((name) => {
    const at = `${dir}/${name}`;
    if (name === "target" || name === "node_modules" || name.startsWith(".")) return [];
    return statSync(at).isDirectory() ? rustFiles(at) : name.endsWith(".rs") ? [at] : [];
  });

test("every source place the format table names is there", () => {
  const places = named.map(placeOf).filter((p): p is string => p !== null);
  assert.ok(places.length >= 10, `the table names its sources: ${places.length}`);
  assert.deepEqual(places.filter((p) => !isThere(p)), [], "named in docs/FORMAT_MATRIX.md and not in the repository");
});

test("every test the format table names by its name is a test in the code", () => {
  // A test's name as the table writes it: a sentence of six words or more in small letters, joined by underscores
  // (a database setting such as default_transaction_read_only is shorter, and is none).
  const tests = named.filter((t) => /^[a-z][a-z0-9_]+$/.test(t) && t.split("_").length >= 6);
  assert.ok(tests.length >= 5, `the table names tests: ${tests.length}`);
  const code = [...rustFiles(`${root}crates`), ...rustFiles(`${root}src-tauri/src`)].map((f) => readFileSync(f, "utf8")).join("\n");
  assert.deepEqual(tests.filter((name) => !code.includes(`fn ${name}(`)), [], "named in docs/FORMAT_MATRIX.md and not a function in the code");
});
