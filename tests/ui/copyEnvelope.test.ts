import { test } from "node:test";
import assert from "node:assert/strict";
import { envelopeChoice } from "../../src/features/table/copyFormats.ts";

const episode = (id: string, sealed: boolean | null) => ({ id, sealed });

test("a new .SData file of an episode's format can be encrypted or not, by default as that episode's client has it", () => {
  assert.deepEqual(envelopeChoice(episode("ep6", true), false), { key: "ep6", sealed: true });
  assert.deepEqual(envelopeChoice(episode("ep4", false), false), { key: "ep4", sealed: false });
  // Episode 8's BinarySData and a file no client encrypts have no such choice (the backend's `sealed` is null).
  assert.equal(envelopeChoice(episode("ep8-db", null), false), null);
  // Into a client, the Replace keeps the entry's own envelope: no choice.
  assert.equal(envelopeChoice(episode("ep6", true), true), null);
});
