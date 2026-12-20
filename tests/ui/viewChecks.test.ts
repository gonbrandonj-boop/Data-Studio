// The 3D view's own checks (features/selftest/viewChecks.ts), which `data-studio.exe --test-gizmos` runs in the program's
// page: here under node, so a change that breaks one fails the suite before it reaches a build.
import { test } from "node:test";
import assert from "node:assert/strict";
import { viewChecks } from "../../src/features/selftest/viewChecks.ts";

/** The checks of each group, in the groups' order: 774 in all. */
const CHECKS = [107, 114, 516, 19, 178];

test("every check of the view holds, in each of its groups", () => {
  const report = viewChecks();
  assert.deepEqual(report.groups.flatMap((g) => g.failed.map((why) => `${g.name}: ${why}`)), []);
  assert.equal(report.failed, 0);
  assert.deepEqual(report.groups.map((g) => g.name), ["perspective", "orthographic", "handles", "selection", "surface picking"]);
  // No group passes by asking nothing, and the total is the groups' sum.
  for (const g of report.groups) assert.ok(g.checks > 0, `${g.name} made no check`);
  assert.equal(report.checks, report.groups.reduce((n, g) => n + g.checks, 0));
  // How many checks each group makes: a change that makes a group ask less is seen here. (How often each kind of the
  // handles' checks is asked is counted by the checks themselves.)
  assert.deepEqual(report.groups.map((g) => g.checks), CHECKS);
});

test("the checks are the same each time they run", () => {
  assert.deepEqual(viewChecks(), viewChecks());
});
