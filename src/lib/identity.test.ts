import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import {
  IDENTITIES,
  DEFAULT_IDENTITY,
  TOKEN_KEYS,
  BRAND_KEYS,
  contrast,
  contrastIssues,
  findIdentity,
  paletteIssues,
  validateIdentity,
} from "./identity.ts";
import { BRAND_FILES, colorize, stripColors } from "./brand.ts";

const root = new URL("../../", import.meta.url);
const read = (path: string) => readFileSync(new URL(path, root), "utf8");
const mono = findIdentity(DEFAULT_IDENTITY);

test("ten identities with unique ids; monochrome is the default", () => {
  assert.equal(IDENTITIES.length, 10);
  assert.equal(new Set(IDENTITIES.map((i) => i.id)).size, 10);
  assert.equal(DEFAULT_IDENTITY, "monochrome");
  assert.equal(IDENTITIES[0]?.id, "monochrome");
  assert.equal(findIdentity("does-not-exist").id, "monochrome");
});

test("monochrome tokens are exactly the approved :root values", () => {
  const css = read("src/styles.css");
  const block = css.slice(css.indexOf(":root {"), css.indexOf("}", css.indexOf(":root {")));
  for (const key of TOKEN_KEYS) {
    const m = block.match(new RegExp(`--${key}: (#[0-9a-f]{6});`));
    assert.ok(m, `--${key} missing from :root`);
    assert.equal(mono.tokens[key], m[1], key);
  }
});

test("contrast follows the WCAG 2 formula", () => {
  assert.equal(contrast("#000000", "#ffffff").toFixed(2), "21.00");
  assert.equal(contrast("#777777", "#ffffff").toFixed(2), "4.48");
  assert.equal(contrast("#ffffff", "#777777"), contrast("#777777", "#ffffff"));
});

test("every identity meets WCAG AA for text, controls and indicators", () => {
  for (const identity of IDENTITIES) assert.deepEqual(contrastIssues(identity), [], identity.id);
});

test("every colour of an identity belongs to its own palette", () => {
  for (const identity of IDENTITIES) assert.deepEqual(paletteIssues(identity), [], identity.id);
  const foreign = structuredClone(findIdentity("cereza-mantequilla"));
  foreign.tokens["chart-series-1"] = "#2266dd"; // a blue that is not in Cereza & Mantequilla
  assert.ok(paletteIssues(foreign).some((e) => e.includes("chart-series-1")));
  const grey = structuredClone(findIdentity("cereza-mantequilla"));
  grey.tokens.surface = "#808080"; // a plain grey: Cereza & Mantequilla has no neutral anchor
  assert.ok(paletteIssues(grey).some((e) => e.includes("surface")));
});

test("every shipped identity passes validation", () => {
  for (const identity of IDENTITIES) assert.deepEqual(validateIdentity(identity), [], identity.id);
});

test("validation rejects incomplete or malformed identities", () => {
  const ok = structuredClone(mono);
  assert.deepEqual(validateIdentity(ok), []);
  assert.ok(validateIdentity(null).length > 0);
  assert.ok(validateIdentity({ ...ok, id: "Bad Id" }).length > 0);
  assert.ok(validateIdentity({ ...ok, scheme: "sepia" }).length > 0);
  const missing = structuredClone(ok) as { tokens: Record<string, string> };
  delete missing.tokens["text-primary"];
  assert.ok(validateIdentity(missing).some((e) => e.includes("text-primary")));
  const badHex = structuredClone(ok);
  badHex.tokens.surface = "white";
  assert.ok(validateIdentity(badHex).some((e) => e.includes("surface")));
  const script = structuredClone(ok);
  script.brand.rear = "url(javascript:alert(1))";
  assert.ok(validateIdentity(script).some((e) => e.includes("rear")));
  assert.equal(TOKEN_KEYS.length, 31);
  assert.equal(BRAND_KEYS.length, 10);
});

test("colorize reproduces the original monochrome brand files byte for byte", () => {
  for (const { name, source } of BRAND_FILES) {
    const svg = read(source);
    assert.equal(colorize(svg, mono.brand), svg, name);
  }
});

test("colorize changes colours only, never geometry", () => {
  for (const identity of IDENTITIES) {
    for (const { name, source } of BRAND_FILES) {
      const svg = read(source);
      assert.equal(stripColors(colorize(svg, identity.brand)), stripColors(svg), `${identity.id}/${name}`);
    }
  }
});

test("generated brand files match the registry", () => {
  for (const identity of IDENTITIES.filter((i) => i.id !== DEFAULT_IDENTITY)) {
    for (const { name, source } of BRAND_FILES) {
      const file = `assets/identities/${identity.id}/${name}.svg`;
      assert.ok(existsSync(new URL(file, root)), `${file} missing: run npm run brand`);
      assert.equal(read(file), colorize(read(source), identity.brand), file);
    }
  }
});
