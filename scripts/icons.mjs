// Writes the native icons (ICO, ICNS and the PNG sizes Linux uses) of each identity from its
// app-icon.svg, with the Tauri CLI. Monochrome keeps the originals in assets/installer.
// Run after `npm run brand`: npm run icons
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { IDENTITIES } from "../src/lib/identity.ts";

const FILES = { "icon.ico": "icon.ico", "icon.icns": "icon.icns", "32x32.png": "icon-32.png", "128x128.png": "icon-128.png", "128x128@2x.png": "icon-256.png", "icon.png": "icon-512.png" };

for (const { id } of IDENTITIES) {
  if (id === "monochrome") continue;
  const out = mkdtempSync(join(tmpdir(), "fmf-icons-"));
  execFileSync(process.execPath, ["node_modules/@tauri-apps/cli/tauri.js", "icon", `assets/identities/${id}/app-icon.svg`, "-o", out], { stdio: "pipe" });
  for (const [from, to] of Object.entries(FILES)) copyFileSync(join(out, from), `assets/identities/${id}/${to}`);
  rmSync(out, { recursive: true });
  console.log(id);
}
