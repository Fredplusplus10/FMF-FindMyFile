// Development-only demo backend (`npm run demo`): synthetic files, no disk access.
// Used to review the UI and take screenshots without exposing anyone's real paths.
// The production build never includes this module.
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { FileEntry, GroupView, Bucket, CategoryKey } from "../lib/api";

const GB = 1024 ** 3;
const MB = 1024 ** 2;
const DAY = 86_400;
const NOW = Math.floor(Date.now() / 1000);
const HOME = "C:\\Users\\Alex";
const ROOTS = [
  { label: "Descargas", display: `${HOME}\\Downloads`, icon: "downloads" },
  { label: "Vídeos", display: `${HOME}\\Videos`, icon: "videos" },
  { label: "Imágenes", display: `${HOME}\\Pictures`, icon: "images" },
  { label: "Documentos", display: `${HOME}\\Documents`, icon: "documents" },
  { label: "Escritorio", display: `${HOME}\\Desktop`, icon: "desktop" },
];

const files: FileEntry[] = [];
const groups: { members: number[]; keep: number; reason: "outside_downloads" | "oldest" }[] = [];
function add(root: number, sub: string, name: string, size: number, category: CategoryKey, ageDays: number): number {
  const id = files.length;
  const dir = sub ? `${ROOTS[root]!.display}\\${sub}` : ROOTS[root]!.display;
  files.push({ id, display: `${dir}\\${name}`, name, size, modified: NOW - ageDays * DAY, root, in_downloads: root === 0, category, links: 1, removed: false });
  return id;
}
function dup(keep: [number, string], copies: [number, string, string?][], name: string, size: number, cat: CategoryKey, age: number) {
  const k = add(keep[0], keep[1], name, size, cat, age + 200);
  const ids = copies.map(([r, sub, alt]) => add(r, sub, alt ?? name, size, cat, age));
  groups.push({ members: [k, ...ids], keep: k, reason: "outside_downloads" });
}
dup([1, "Viajes"], [[0, ""], [0, "Archivos"]], "vacaciones_4K.mp4", 1.8 * GB, "video", 40);
dup([3, "Proyectos"], [[0, ""], [0, "Archivos", "proyecto_final (1).zip"]], "proyecto_final.zip", 1.2 * GB, "archive", 20);
dup([2, "2025"], [[0, ""], [4, ""], [0, "Fotos"]], "IMG_8421.jpg", 0.41 * GB, "image", 300);
dup([3, ""], [[0, ""]], "informe.pdf", 0.9 * GB, "document", 500);
dup([3, "Trabajo"], [[4, ""]], "presentacion.pptx", 0.3 * GB, "presentation", 90);
dup([1, ""], [[0, ""]], "boda_montaje.mov", 2.6 * GB, "video", 900);
dup([2, "Capturas"], [[4, ""]], "Captura de pantalla 2026-03-02.png", 2.1 * MB, "image", 280);
dup([3, "Finanzas"], [[0, ""]], "factura_marzo.pdf", 180 * 1024, "document", 260);
dup([1, "Música"], [[0, ""]], "concierto.mp4", 0.8 * GB, "video", 1400);
dup([3, ""], [[0, ""]], "setup_editor.exe", 140 * MB, "installer", 420);
add(0, "", "proyecto_v2.zip", 840 * MB, "archive", 1);
add(3, "", "proyecto.docx", 2.4 * MB, "document", 30);
add(4, "", "proyecto.pdf", 4.1 * MB, "document", 12);
add(0, "", "presupuesto_v3.xlsx", 96 * 1024, "spreadsheet", 3);
add(3, "", "presupuesto_v2.xlsx", 88 * 1024, "spreadsheet", 40);
for (let i = 0; i < 40; i++) add(i % 5, i % 3 ? "Varios" : "", `archivo_${String(i + 1).padStart(3, "0")}.dat`, (i + 3) * 37 * MB, "other", i * 17);

const groupViews = (): GroupView[] => groups
  .map((g, id) => ({ ...g, id, live: g.members.filter((m) => !files[m]!.removed) }))
  .filter((g) => g.live.length > 1)
  .map((g) => {
    const size = files[g.members[0]!]!.size;
    const keep = g.live.includes(g.keep) ? g.keep : g.live[0]!;
    return { id: g.id, size, hash: "3f9a1c07b2e4", wasted: size * (g.live.length - 1), keep, reason: g.reason, members: g.live.map((m) => files[m]!) };
  })
  .sort((a, b) => b.wasted - a.wasted);

const ageKey = (m: number): [string, string] => {
  const a = NOW - m;
  return a < 30 * DAY ? ["month", "Último mes"] : a < 365 * DAY ? ["year", "Último año"] : a < 3 * 365 * DAY ? ["three_years", "1–3 años"] : ["older", "Más de 3 años"];
};
const TYPE_LABEL: Record<string, string> = { image: "Imágenes", video: "Vídeos", archive: "Comprimidos", document: "Documentos", presentation: "Presentaciones", installer: "Instaladores", other: "Otros" };

function buckets(keyOf: (f: FileEntry) => [string, string]): Bucket[] {
  const map = new Map<string, Bucket>();
  for (const g of groupViews()) for (const f of g.members) if (f.id !== g.keep) {
    const [key, label] = keyOf(f);
    const b = map.get(key) ?? { key, label, bytes: 0, copies: 0 };
    b.bytes += f.size; b.copies += 1; map.set(key, b);
  }
  return [...map.values()].sort((a, b) => b.bytes - a.bytes);
}
const summary = () => {
  const gs = groupViews();
  const live = files.filter((f) => !f.removed);
  return {
    analyzed_bytes: live.reduce((a, f) => a + f.size, 0) + 38 * GB, files: live.length + 48_000,
    redundant_copies: gs.reduce((a, g) => a + g.members.length - 1, 0), recoverable_bytes: gs.reduce((a, g) => a + g.wasted, 0),
    groups: gs.length, similar_groups: 2, skipped: 14, unverifiable: 0,
    by_folder: buckets((f) => [String(f.root), ROOTS[f.root]!.label]),
    by_type: buckets((f) => [f.category, TYPE_LABEL[f.category] ?? "Otros"]),
    by_age: buckets((f) => ageKey(f.modified)),
  };
};
const similar = [
  { key: "proyecto.zip", members: [files.find((f) => f.name === "proyecto_final.zip")!, files.find((f) => f.name === "proyecto_v2.zip")!], context: null },
  { key: "presupuesto.xlsx", members: files.filter((f) => f.name.startsWith("presupuesto")), context: null },
];
const roleOf = new Map<number, ["keep" | "duplicate", number]>();
for (const g of groupViews()) for (const f of g.members) roleOf.set(f.id, [f.id === g.keep ? "keep" : "duplicate", g.id]);
const simIds = new Set(similar.flatMap((s) => s.members.map((m) => m.id)));

let scanning = false;
let watching = false;
const page = <T,>(all: T[], p: number) => ({ items: all.slice(p * 50, p * 50 + 50), total: all.length, page: p, page_size: 50 });

mockIPC((cmd, raw) => {
  const a = (raw ?? {}) as Record<string, unknown>;
  switch (cmd) {
    case "get_candidates":
      return ROOTS.map((r, id) => ({ id, label: r.label, path: r.display, icon: r.icon, default_selected: true }));
    case "pick_folder": return null;
    case "get_status":
      return { scanning, has_results: !scanning, stale: false, watching, progress: null, roots: ROOTS.map(({ label, display }) => ({ label, display })), selected: [0, 1, 2, 3, 4] };
    case "start_scan": {
      scanning = true;
      let done = 0;
      const tick = window.setInterval(() => {
        done += 2600;
        void emit("scan-progress", { phase: "verifying", files: 48_320, done: Math.min(done, 48_320), total: 48_320 });
        if (done >= 48_320) { window.clearInterval(tick); scanning = false; void emit("scan-finished", true); }
      }, 250);
      return null;
    }
    case "cancel_scan": return null;
    case "get_overview":
      return { summary: summary(), roots: ROOTS, downloads_root: 0, recommendations: [
        { title: "Descargas guarda el 58 % del espacio redundante", detail: "Revisa primero las copias de Descargas: casi siempre ya existe otra copia organizada." },
        { title: "12 archivos sueltos pueden ordenarse", detail: "Organizar propone una carpeta para cada uno según su tipo y su nombre." },
        { title: "3 instaladores con más de 90 días en Descargas", detail: "Si el programa ya está instalado, el instalador suele sobrar." },
      ] };
    case "list_redundant": {
      const out = [];
      for (const g of groupViews()) for (const f of g.members) if (f.id !== g.keep) {
        const ok = a.dim === "folder" ? String(f.root) === a.key : a.dim === "type" ? f.category === a.key : a.dim === "age" ? ageKey(f.modified)[0] === a.key : true;
        if (ok) out.push({ file: f, group: g.id, keep: files[g.keep]!, reason: g.reason, copies: g.members.length, locations: g.members.map((m) => m.display) });
      }
      return out.sort((x, y) => y.file.size - x.file.size);
    }
    case "list_files": {
      const q = String(a.query ?? "").toLowerCase();
      const rows = files.filter((f) => !f.removed && (!q || f.display.toLowerCase().includes(q)) && (!a.category || f.category === a.category))
        .map((f) => { const r = roleOf.get(f.id); return { ...f, status: r?.[0] ?? (simIds.has(f.id) ? "similar" : "unique"), group: r?.[1] ?? null }; })
        .sort((x, y) => y.size - x.size);
      return page(rows, Number(a.page ?? 0));
    }
    case "list_groups": {
      const all = groupViews().filter((g) => a.root == null || g.members.some((m) => m.id !== g.keep && m.root === a.root));
      const at = a.focus == null ? -1 : all.findIndex((g) => g.id === a.focus);
      return page(all, at >= 0 ? Math.floor(at / 50) : Number(a.page ?? 0));
    }
    case "list_similar": return similar;
    case "save_context": { const s = similar.find((x) => x.key === a.key); if (s) (s as { context: unknown }).context = a.choice; return null; }
    case "get_organize": return {
      recommendations: [
        { title: "12 archivos sueltos en Descargas y Escritorio", detail: "Cada uno tiene una carpeta sugerida según su tipo y su nombre." },
        { title: "Las capturas de pantalla van juntas", detail: "Se proponen en Imágenes/Capturas para que no se mezclen con tus fotos." },
      ],
      moves: [
        { file: 40, from: `${HOME}\\Downloads\\proyecto_v2.zip`, to_display: `${HOME}\\Documents\\Archivos comprimidos\\proyecto_v2.zip`, reason: "Archivo comprimido", conflict: null },
        { file: 43, from: `${HOME}\\Downloads\\presupuesto_v3.xlsx`, to_display: `${HOME}\\Documents\\Hojas de cálculo\\presupuesto_v3.xlsx`, reason: "Hoja de cálculo", conflict: null },
        { file: 42, from: `${HOME}\\Desktop\\proyecto.pdf`, to_display: `${HOME}\\Documents\\PDF\\proyecto.pdf`, reason: "Documento PDF", conflict: null },
        { file: 3, from: `${HOME}\\Downloads\\proyecto_final.zip`, to_display: `${HOME}\\Documents\\Archivos comprimidos\\proyecto_final.zip`, reason: "Archivo comprimido", conflict: "Ya existe un archivo con ese nombre en el destino" },
      ],
    };
    case "create_cleanup_plan": case "create_organize_plan": {
      const ids = (a.files as number[]) ?? [];
      const move = cmd === "create_organize_plan";
      const ops = ids.map((id) => {
        const f = files[id]!;
        const g = groupViews().find((x) => x.members.some((m) => m.id === id));
        return { file: id, display: f.display, size: f.size, action: move ? { kind: "move", to_display: `${HOME}\\Documents\\${f.name}` } : { kind: "cache", keep: g?.keep ?? 0, keep_display: files[g?.keep ?? 0]!.display, hash: "x" } };
      });
      return { id: "demo-plan", created_at: Math.floor(Date.now() / 1000), ops, total_bytes: ops.reduce((s, o) => s + o.size, 0) };
    }
    case "execute_plan": return [];
    case "list_cache": return { entries: [
      { id: "1", original: `${HOME}\\Downloads\\boda_montaje.mov`, name: "boda_montaje.mov", size: 2.6 * GB, deleted_at: NOW - 3 * DAY, expires_at: NOW + 27 * DAY },
      { id: "2", original: `${HOME}\\Downloads\\informe.pdf`, name: "informe.pdf", size: 0.9 * GB, deleted_at: NOW - 3 * DAY, expires_at: NOW + 27 * DAY },
    ], total_bytes: 3.5 * GB, max_bytes: 5 * GB, max_days: 30 };
    case "restore_cached": return `${HOME}\\Downloads\\informe.pdf`;
    case "list_history": return [
      { id: "c", at: NOW - 3 * DAY, kind: "cleanup", done: true, items: [{ file: `${HOME}\\Downloads\\boda_montaje.mov`, size: 2.6 * GB, status: "cached", detail: "En la caché de borrado (restaurable)" }, { file: `${HOME}\\Downloads\\informe.pdf`, size: 0.9 * GB, status: "cached", detail: "En la caché de borrado (restaurable)" }] },
      { id: "o", at: NOW - 3 * DAY - 900, kind: "organize", done: true, items: [{ file: `${HOME}\\Downloads\\a.zip`, size: 200 * MB, status: "moved", detail: "" }, { file: `${HOME}\\Downloads\\b.zip`, size: 140 * MB, status: "moved", detail: "" }] },
      { id: "s", at: NOW - 3 * DAY - 2400, kind: "scan", done: true, items: [{ file: "5 carpetas", size: 186.4 * GB, status: "done", detail: "48320 archivos · 186 grupos verificados" }] },
    ];
    case "get_settings": return { cache_max_gb: 5, cache_max_days: 30 };
    case "save_settings": return a.settings;
    case "set_watch": watching = Boolean(a.enabled); void emit("watch-change", null); return null;
    case "get_changes": return [
      { at: NOW - 600, kind: "Nuevo", path: `${HOME}\\Downloads\\proyecto_v2.zip` },
      { at: NOW - 780, kind: "Modificado", path: `${HOME}\\Documents\\informe.pdf` },
      { at: NOW - 1700, kind: "Nuevo", path: `${HOME}\\Pictures\\IMG_8421.jpg` },
      { at: NOW - 2400, kind: "Movido o renombrado", path: `${HOME}\\Downloads\\recursos.zip` },
    ];
    case "reveal": return null;
    default: return null;
  }
}, { shouldMockEvents: true });

// `?go=<tab label>` opens a tab after start-up, for screenshots of each screen.
const go = new URLSearchParams(location.search).get("go");
if (go) {
  // Clicks each button as soon as it is on screen and enabled.
  const steps = go === "Analizando" ? ["Analizar", "Iniciar análisis"]
    : go === "Confirmar" ? ["Duplicados", "Seleccionar copias sugeridas", "Revisar selección"] : [go];
  const next = () => {
    const b = [...document.querySelectorAll("button")].find((x) => x.textContent?.trim() === steps[0] && !x.disabled);
    if (b) { b.click(); steps.shift(); }
    if (steps.length) window.setTimeout(next, 30);
  };
  next();
}
