// Draws, in a private headless browser and with synthetic files only:
//   assets/identities/<id>/{logo,logo-fmf,isotipo,app-icon}.png   transparent brand files
//   assets/identities/<id>/preview.png                            overview shown in the gallery
//   docs/screenshots/identities/<id>/*.png                        four screens in each identity
// Needs `npm run demo` running and Chrome or Edge: CHROME=<path> npm run captures
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { IDENTITIES } from "../src/lib/identity.ts";

const BASE = process.env.DEMO_URL ?? "http://127.0.0.1:1420/";
const PORT = 9334;
const SCREENS = { resumen: "", mapa: "Mapa", duplicados: "Duplicados", ajustes: "Ajustes" };
const LOGOS = { logo: [1206, 288], "logo-fmf": [747, 288], isotipo: [288, 288], "app-icon": [384, 384] };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

if (!process.env.CHROME) throw new Error("Set CHROME to the path of Chrome or Edge.");
const browser = spawn(process.env.CHROME, ["--headless=new", `--remote-debugging-port=${PORT}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), "fmf-captures-"))}`, "--no-first-run", "--hide-scrollbars", "about:blank"], { stdio: "ignore" });
let tab;
for (let i = 0; i < 60 && !tab; i++) {
  await wait(200);
  tab = await fetch(`http://127.0.0.1:${PORT}/json`).then((r) => r.json()).then((l) => l.find((t) => t.type === "page"), () => undefined);
}
const ws = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let last = 0;
const pending = new Map();
ws.onmessage = ({ data }) => { const m = JSON.parse(data); pending.get(m.id)?.(m.result); pending.delete(m.id); };
const send = (method, params = {}) => new Promise((r) => { pending.set(++last, r); ws.send(JSON.stringify({ id: last, method, params })); });
const size = (width, height, deviceScaleFactor = 1) => send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor, mobile: false });
const shot = async (file) => writeFileSync(file, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64"));
const open = async (url) => {
  await send("Page.navigate", { url });
  await wait(1200);
  await send("Runtime.evaluate", { expression: "document.fonts.ready.then(() => Promise.all([...document.images].filter((i) => i.loading !== 'lazy').map((i) => i.decode().catch(() => 0)))).then(() => 1)", awaitPromise: true });
};

for (const { id } of IDENTITIES) {
  const assets = `assets/identities/${id}`;
  mkdirSync(assets, { recursive: true });
  if (id !== "monochrome") { // its brand PNG files are the originals in assets/brand
    await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    for (const [name, [w, h]] of Object.entries(LOGOS)) {
      await size(w, h);
      const svg = readFileSync(`${assets}/${name}.svg`, "utf8").replace(/<svg([^>]*)>/, (_, a) => `<svg${a.replace(/\s(width|height)="[^"]*"/g, "")} style="display:block;width:${w}px;height:${h}px">`);
      await open(`data:text/html;base64,${Buffer.from(`<!doctype html><style>body{margin:0}</style>${svg}`).toString("base64")}`);
      await shot(`${assets}/${name}.png`);
    }
    await send("Emulation.setDefaultBackgroundColorOverride", {});
  }
  await size(1320, 860, 0.5);
  await open(`${BASE}?identity=${id}`);
  await shot(`${assets}/preview.png`);
}
// Once every preview exists: the gallery shows all of them.
for (const { id } of IDENTITIES) {
  const docs = `docs/screenshots/identities/${id}`;
  mkdirSync(docs, { recursive: true });
  await size(1320, 860);
  for (const [name, go] of Object.entries(SCREENS)) {
    await open(`${BASE}?identity=${id}&go=${go}`);
    if (name === "ajustes") {
      await send("Runtime.evaluate", { expression: 'document.querySelector("#ids-title").scrollIntoView({ block: "start" })' });
      await wait(700);
    }
    await shot(`${docs}/${name}.png`);
  }
  console.log(id);
}
await send("Browser.close");
browser.kill();
