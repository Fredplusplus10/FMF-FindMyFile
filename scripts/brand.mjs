// Writes each identity's logo, logo-fmf, isotipo and app-icon SVGs from the one monochrome geometry.
// Monochrome keeps the originals in assets/brand. Run: npm run brand
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { IDENTITIES } from "../src/lib/identity.ts";
import { BRAND_FILES, colorize } from "../src/lib/brand.ts";

for (const identity of IDENTITIES) {
  if (identity.id === "monochrome") continue;
  const dir = `assets/identities/${identity.id}`;
  mkdirSync(dir, { recursive: true });
  for (const { name, source } of BRAND_FILES) writeFileSync(`${dir}/${name}.svg`, colorize(readFileSync(source, "utf8"), identity.brand));
}
console.log("brand SVGs written");
