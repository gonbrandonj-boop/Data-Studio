import { test } from "node:test";
import assert from "node:assert/strict";
import { settingMatches } from "../../src/components/ui/settingsSearch.ts";

test("a blank query matches everything", () => {
  assert.equal(settingMatches("", "Table editor"), true);
  assert.equal(settingMatches("   ", undefined), true);
});

test("matches the label, the hint or the group, in any case", () => {
  assert.equal(settingMatches("AUTO-save", "Table editor", "Auto-save", "Saves a table 2 seconds after"), true);
  assert.equal(settingMatches("seconds", "Table editor", "Auto-save", "Saves a table 2 seconds after"), true);
  assert.equal(settingMatches("table EDITOR", "Table editor", "Auto-save"), true);
});

test("every word must be found, and a miss hides the setting", () => {
  assert.equal(settingMatches("font size", "Text editor", "Font", "Size"), true);
  assert.equal(settingMatches("font colour", "Text editor", "Font", "Size"), false);
  assert.equal(settingMatches("keys", "Text editor", null, undefined), false);
});
