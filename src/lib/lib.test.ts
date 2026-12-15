import { test } from "node:test";
import assert from "node:assert/strict";
import { squarify } from "./treemap.ts";
import { bytes, percent, folderOf, plural } from "./format.ts";

const W = 800;
const H = 500;
const values = [500, 300, 120, 60, 15, 5];

test("treemap areas are proportional to the values", () => {
  const cells = squarify(values, (v) => v, W, H);
  const total = values.reduce((a, b) => a + b, 0);
  assert.equal(cells.length, values.length);
  for (const c of cells) {
    assert.ok(Math.abs(c.w * c.h - (c.item / total) * W * H) < 1e-6, `cell ${c.item}`);
  }
});

test("treemap cells stay inside the box and do not overlap", () => {
  const cells = squarify(values, (v) => v, W, H);
  const eps = 1e-6;
  for (const c of cells) {
    assert.ok(c.x >= -eps && c.y >= -eps && c.x + c.w <= W + eps && c.y + c.h <= H + eps);
  }
  for (let i = 0; i < cells.length; i++) {
    for (let j = i + 1; j < cells.length; j++) {
      const a = cells[i]!;
      const b = cells[j]!;
      const ox = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
      const oy = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
      assert.ok(ox <= eps || oy <= eps, `cells ${a.item} and ${b.item} overlap`);
    }
  }
});

test("treemap ignores zero values and empty input", () => {
  assert.deepEqual(squarify([], (v: number) => v, W, H), []);
  assert.equal(squarify([0, 10, 0], (v) => v, W, H).length, 1);
  assert.deepEqual(squarify([10], (v) => v, 0, H), []);
});

test("bytes use binary units and a decimal comma", () => {
  assert.equal(bytes(512), "512 B");
  assert.equal(bytes(1536), "1,5 KB");
  assert.equal(bytes(1.2 * 1024 ** 3), "1,2 GB");
  assert.equal(bytes(840 * 1024 ** 2), "840 MB");
});

test("percent never shows 0 % for a non-zero part", () => {
  assert.equal(percent(1, 1000), "<1 %");
  assert.equal(percent(0, 0), "0 %");
  assert.equal(percent(133, 1000), "13 %");
});

test("folderOf handles both separators", () => {
  assert.equal(folderOf("C:\\Data\\a.zip"), "C:\\Data");
  assert.equal(folderOf("/home/u/a.zip"), "/home/u");
});

test("quantities agree with their noun", () => {
  assert.equal(plural(1, "grupo", "grupos"), "1 grupo");
  assert.equal(plural(0, "grupo", "grupos"), "0 grupos");
  assert.equal(plural(48079, "archivo"), "48.079 archivos");
});
