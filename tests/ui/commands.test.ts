import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";

const root = new URL("../../", import.meta.url);
const handlers = /generate_handler!\s*\[([\s\S]*?)\n\s*\]/.exec(readFileSync(new URL("src-tauri/src/lib.rs", root), "utf8"))![1]!;
const registered = new Set([...handlers.replace(/\/\/.*/g, "").matchAll(/(\w+)\s*(?=,|$)/g)].map((m) => m[1]!));
const page = readdirSync(new URL("src/", root), { recursive: true, encoding: "utf8" })
  .filter((f) => /\.tsx?$/.test(f))
  .map((f) => readFileSync(new URL(`src/${f.replaceAll("\\", "/")}`, root), "utf8"));

test("every command the page calls is one the app registers", () => {
  const called = new Set(page.flatMap((text) => [...text.matchAll(/\b(?:invoke|call|invokeRaw)\s*(?:<[^()]*?>)?\(\s*"([a-z0-9_]+)"/g)].map((m) => m[1]!)));
  assert.ok(called.size > 200, `only ${called.size} calls found: the search no longer knows how the page calls`);
  assert.deepEqual([...called].filter((name) => !registered.has(name)), []);
});
