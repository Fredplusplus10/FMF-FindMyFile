import { test } from "node:test";
import assert from "node:assert/strict";
import { EMPTY, dropGroup, isLast, selectOnly, toggle } from "./selection.ts";

const group = { id: 7, files: 3, size: 10 }; // files 1 (kept), 2 and 3
const other = { id: 8, files: 2, size: 5 }; // files 20 and 21

test("F12: suggested copies replace what was chosen in that group", () => {
  // The user had picked the file that the suggestion keeps.
  const before = toggle(toggle(EMPTY, other, 20), group, 1);
  const after = selectOnly(before, group, [2, 3]);
  assert.deepEqual([...after.keys()].sort((a, b) => a - b), [2, 3, 20]);
});

test("one file of the group always stays out of the selection", () => {
  const two = toggle(toggle(EMPTY, group, 1), group, 2);
  assert.equal(isLast(two, group, 3), true);
  assert.equal(toggle(two, group, 3), two, "the last copy cannot be added");
  assert.equal(isLast(two, group, 2), false, "a chosen file can always be released");
  assert.deepEqual([...toggle(two, group, 2).keys()], [1]);
  assert.equal(isLast(two, other, 20), false, "groups do not affect each other");
});

test("dropping a group leaves the others alone", () => {
  const both = toggle(toggle(EMPTY, other, 20), group, 2);
  assert.deepEqual([...dropGroup(both, group.id).keys()], [20]);
});
