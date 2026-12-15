// Development-only demo backend (`npm run demo`): synthetic files, no disk access.
// Used to review the UI and take screenshots without exposing anyone's real paths.
// The production build never includes this module.
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { Bucket, CategoryKey, Dim, FileEntry, GroupRow, HistoryRecord, KeepReason, SimilarView, Status } from "../lib/api";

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
const groups: { members: number[]; keep: number; reason: KeepReason }[] = [];
function add(root: number, sub: string, name: string, size: number, category: CategoryKey, ageDays: number): number {
  const id = files.length;
  const dir = sub ? `${ROOTS[root]!.display}\\${sub}` : ROOTS[root]!.display;
  files.push({ id, display: `${dir}\\${name}`, name, size, modified: NOW - ageDays * DAY, root, in_downloads: root === 0, category, links: 1, alias_of: null, unverified: false, removed: false });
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
// Copies outside Descargas, so that the map has several blocks.
dup([1, "Originales"], [[1, "Editados"]], "entrevista.mov", 4.4 * GB, "video", 120);
dup([1, "Originales"], [[1, "Pendientes"]], "dron_costa.mp4", 2.3 * GB, "video", 700);
dup([2, "2024"], [[2, "Móvil"]], "album_boda.zip", 3.1 * GB, "archive", 600);
dup([3, "Copias"], [[3, "Trabajo"]], "archivo_2023.zip", 1.9 * GB, "archive", 1200);
dup([3, "Trabajo"], [[4, "Temporal"]], "plano.psd", 1.1 * GB, "image", 60);
add(0, "", "proyecto_v2.zip", 840 * MB, "archive", 1);
add(3, "", "proyecto.docx", 2.4 * MB, "document", 30);
add(4, "", "proyecto.pdf", 4.1 * MB, "document", 12);
add(0, "", "presupuesto_v3.xlsx", 96 * 1024, "spreadsheet", 3);
add(3, "", "presupuesto_v2.xlsx", 88 * 1024, "spreadsheet", 40);
for (let i = 0; i < 40; i++) add(i % 5, i % 3 ? "Varios" : "", `archivo_${String(i + 1).padStart(3, "0")}.dat`, (i + 3) * 37 * MB, "other", i * 17);

type Group = GroupRow & { all: FileEntry[] };
const groupViews = (): Group[] => groups
  .map((g, id) => {
    const all = [g.keep, ...g.members.filter((m) => m !== g.keep)].map((m) => files[m]!);
    const size = all[0]!.size;
    return { id, size, wasted: size * (all.length - 1), files: all.length, keep: all[0]!, reason: g.reason, all };
  })
  .sort((a, b) => b.wasted - a.wasted);
const redundant = () => groupViews().flatMap((g) => g.all.slice(1).map((f) => ({ f, g })));

const ageKey = (m: number): [string, string] => {
  const a = NOW - m;
  return a < 30 * DAY ? ["month", "Último mes"] : a < 365 * DAY ? ["year", "Último año"] : a < 3 * 365 * DAY ? ["three_years", "1–3 años"] : ["older", "Más de 3 años"];
};
const TYPE_LABEL: Record<string, string> = { image: "Imágenes", video: "Vídeos", archive: "Comprimidos", document: "Documentos", presentation: "Presentaciones", installer: "Instaladores", other: "Otros" };

const bucketOf: Record<Dim, (f: FileEntry) => [string, string]> = {
  folder: (f) => [String(f.root), ROOTS[f.root]!.label],
  type: (f) => [f.category, TYPE_LABEL[f.category] ?? "Otros"],
  age: (f) => ageKey(f.modified),
};
function buckets(dim: Dim): Bucket[] {
  const map = new Map<string, Bucket>();
  for (const { f } of redundant()) {
    const [key, label] = bucketOf[dim](f);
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
    redundant_copies: gs.reduce((a, g) => a + g.files - 1, 0), recoverable_bytes: gs.reduce((a, g) => a + g.wasted, 0),
    groups: gs.length, similar_groups: similar.filter((s) => s.context !== "independent").length, skipped: SKIPPED.length, unverifiable: 0,
    by_folder: buckets("folder"), by_type: buckets("type"), by_age: buckets("age"),
  };
};
const SKIPPED = [
  { display: `${HOME}\\Documents\\Proyectos\\web\\node_modules`, reason: { kind: "managed" } },
  { display: `${HOME}\\Pictures\\Nube\\IMG_0007.jpg`, reason: { kind: "cloud_placeholder" } },
  { display: `${HOME}\\Documents\\Acceso al trabajo`, reason: { kind: "link" } },
  { display: `${HOME}\\Documents\\bloqueado.db`, reason: { kind: "unreadable", detail: "lo está usando otro programa" } },
];
const similar: SimilarView[] = [
  { key: "proyecto.zip", members: [files.find((f) => f.name === "proyecto_final.zip")!, files.find((f) => f.name === "proyecto_v2.zip")!], context: null },
  { key: "presupuesto.xlsx", members: files.filter((f) => f.name.startsWith("presupuesto")), context: null },
];
const move = (root: number, name: string, to: string, reason: string, conflict: string | null = null) => {
  const f = files.find((x) => x.root === root && x.name === name)!;
  return { file: f.id, category: f.category, from: f.display, to_display: `${HOME}\\Documents\\${to}\\${name}`, reason, conflict };
};
const MOVES = [
  move(0, "proyecto_v2.zip", "Archivos comprimidos", "Archivo comprimido"),
  move(0, "presupuesto_v3.xlsx", "Hojas de cálculo", "Hoja de cálculo"),
  move(4, "proyecto.pdf", "PDF", "Documento PDF"),
  move(0, "proyecto_final.zip", "Archivos comprimidos", "Archivo comprimido", "Ya existe un archivo con ese nombre en el destino"),
];
const simIds = new Set(similar.flatMap((s) => s.members.map((m) => m.id)));
const page = <T,>(all: T[], p: unknown, size = 50) => ({ items: all.slice(Number(p ?? 0) * size, Number(p ?? 0) * size + size), total: all.length, page: Number(p ?? 0), page_size: size });

// `?writes=1` shows the screens as they are when changes are allowed; `?identity=` picks colours.
const params = new URLSearchParams(location.search);
let identity = params.get("identity") ?? "monochrome";
let watching = false;
let ticking: number | undefined;
const writeBlock = params.has("writes") ? null : "Versión de diagnóstico: analiza y prepara planes, pero no mueve ni restaura archivos.";
const status = (): Status => ({
  busy: ticking === undefined ? null : "scan", has_results: ticking === undefined && !params.has("empty"), stale: false, watched: watching ? ROOTS.map((r) => r.display) : [],
  tracker_warning: null, progress: null, roots: ROOTS.map(({ label, display }) => ({ label, display })), selected: [0, 1, 2, 3, 4],
  write_block: writeBlock, notices: [],
});
const endScan = (end: string) => { window.clearInterval(ticking); ticking = undefined; void emit("scan-finished", { status: end }); };

mockIPC((cmd, raw) => {
  const a = (raw ?? {}) as Record<string, unknown>;
  switch (cmd) {
    case "get_candidates":
      return ROOTS.map((r, id) => ({ id, label: r.label, path: r.display, icon: r.icon, default_selected: true }));
    case "pick_folder": return null;
    case "get_status": return status();
    case "start_scan": {
      let pass = 1;
      let done = 0;
      const totals = [4_820, 1_240, 412];
      ticking = window.setInterval(() => {
        const total = totals[pass - 1]!;
        done = Math.min(total, done + 160);
        void emit("scan-progress", { phase: "verifying", files: 48_320, pass, done, total });
        if (done === total) { pass += 1; done = 0; }
        if (pass > 3) endScan("done");
      }, 250);
      return null;
    }
    case "cancel": if (ticking !== undefined) endScan("cancelled"); return null;
    case "get_overview":
      return { summary: summary(), roots: ROOTS, recommendations: [
        { title: "Descargas guarda el 58 % del espacio redundante", detail: "Revisa primero las copias de Descargas: casi siempre ya existe otra copia organizada." },
        { title: "12 archivos sueltos pueden ordenarse", detail: "Organizar propone una carpeta para cada uno según su tipo y su nombre." },
        { title: "3 instaladores con más de 90 días en Descargas", detail: "Si el programa ya está instalado, el instalador suele sobrar." },
      ] };
    case "explore_bucket": {
      const tiles = groupViews().map((g) => ({ g, hits: g.all.slice(1).filter((f) => bucketOf[a.dim as Dim](f)[0] === a.key) })).filter((t) => t.hits.length)
        .map(({ g, hits }) => ({ group: g.id, file: g.keep.id, name: g.keep.name, category: g.keep.category, copies: hits.length, bytes: hits.length * g.size }))
        .sort((x, y) => y.bytes - x.bytes);
      const rest = tiles.splice(4);
      return { tiles, rest_groups: rest.length, rest_copies: rest.reduce((n, t) => n + t.copies, 0), rest_bytes: rest.reduce((n, t) => n + t.bytes, 0) };
    }
    case "list_skipped": return page(SKIPPED, a.page);
    case "list_files": {
      const q = String(a.query ?? "").toLowerCase();
      const roles = new Map(groupViews().flatMap((g) => g.all.map((f, i) => [f.id, [i ? "duplicate" : "keep", g.id]] as const)));
      const rows = files.filter((f) => (!q || f.display.toLowerCase().includes(q)) && (!a.category || f.category === a.category) && (a.root == null || f.root === a.root))
        .map((f) => { const r = roles.get(f.id); return { ...f, status: r?.[0] ?? (simIds.has(f.id) ? "similar" : "unique"), group: r?.[1] ?? null }; })
        .sort((x, y) => y.size - x.size);
      return page(rows, a.page);
    }
    case "list_groups": {
      const [dim, key] = (a.bucket ?? []) as [Dim?, string?];
      const all = groupViews().filter((g) => !dim || g.all.slice(1).some((f) => bucketOf[dim](f)[0] === key));
      const at = a.focus == null ? -1 : all.findIndex((g) => g.id === a.focus);
      return page(all, at >= 0 ? Math.floor(at / 50) : a.page);
    }
    case "get_group": { const g = groupViews().find((x) => x.id === a.id)!; return { ...g, members: page(g.all, a.page) }; }
    case "suggested_copies": return groupViews().find((g) => g.id === a.group)!.all.slice(1).map((f) => f.id);
    case "choose_keeper": Object.assign(groups[Number(a.group)]!, { keep: a.file, reason: "chosen" }); return null;
    case "get_similar": {
      const list = similar.filter((s) => (s.context === "independent") === Boolean(a.hidden));
      const at = a.file == null ? -1 : list.findIndex((s) => s.members.some((m) => m.id === a.file));
      const index = Math.max(0, Math.min(at >= 0 ? at : Number(a.index), list.length - 1));
      return { total: list.length, index, hidden: similar.filter((s) => s.context === "independent").length, group: list[index] ?? null };
    }
    case "save_context": Object.assign(similar.find((x) => x.key === a.key)!, { context: a.choice }); return null;
    case "get_organize": return {
      recommendations: [
        { title: `${MOVES.length} archivos sueltos en Descargas y Escritorio`, detail: "Cada uno tiene una carpeta sugerida según su tipo y su nombre." },
        { title: "Las capturas de pantalla van juntas", detail: "Se proponen en Imágenes/Capturas para que no se mezclen con tus fotos." },
      ],
      ready: MOVES.filter((m) => !m.conflict).map((m) => m.file), moves: page(MOVES, a.page),
    };
    case "create_cleanup_plan": case "create_organize_plan": {
      const ops = ((a.files as number[]) ?? []).map((id) => {
        const f = files[id]!;
        const keep = groupViews().find((g) => g.all.includes(f))?.keep;
        return { file: id, display: f.display, size: f.size, action: cmd === "create_organize_plan" || !keep
          ? { kind: "move", to_display: `${HOME}\\Documents\\${f.name}` } : { kind: "cache", keep: keep.id, keep_display: keep.display, hash: "" } };
      });
      return { id: "demo-plan", created_at: NOW, ops, total_bytes: ops.reduce((n, o) => n + o.size, 0) };
    }
    case "execute_plan": return { results: [], warning: null };
    case "list_cache": return { entries: page([
      { id: "1", original: `${HOME}\\Downloads\\boda_montaje.mov`, name: "boda_montaje.mov", size: 2.6 * GB, deleted_at: NOW - 33 * DAY, old: true, restorable: true },
      { id: "2", original: `${HOME}\\Downloads\\informe.pdf`, name: "informe.pdf", size: 0.9 * GB, deleted_at: NOW - 3 * DAY, old: false, restorable: true },
    ], a.page), total_bytes: 3.5 * GB, max_bytes: 5 * GB, max_days: 30, orphans: [] };
    case "restore_cached": return { path: `${HOME}\\Downloads\\informe.pdf`, warning: null };
    case "list_history": {
      const records: HistoryRecord[] = [
        { id: "c", at: NOW - 3 * DAY, kind: "cleanup", done: true, items: [{ file: `${HOME}\\Downloads\\boda_montaje.mov`, size: 2.6 * GB, status: "cached", detail: "En la caché de borrado" }, { file: `${HOME}\\Downloads\\informe.pdf`, size: 0.9 * GB, status: "cached", detail: "En la caché de borrado" }] },
        { id: "o", at: NOW - 3 * DAY - 900, kind: "organize", done: true, items: [{ file: `${HOME}\\Downloads\\a.zip`, size: 200 * MB, status: "moved", detail: "" }, { file: `${HOME}\\Downloads\\b.zip`, size: 140 * MB, status: "blocked", detail: "El archivo cambió desde el análisis" }] },
        { id: "s", at: NOW - 3 * DAY - 2400, kind: "scan", done: true, items: [{ file: "5 carpetas", size: 186.4 * GB, status: "done", detail: "48320 archivos · 186 grupos verificados" }] },
      ];
      return { records, total: records.length, unreadable: 0 };
    }
    case "get_settings": return { cache_max_gb: 5, cache_max_days: 30, identity };
    case "save_limits": return { cache_max_gb: a.maxGb, cache_max_days: a.maxDays, identity };
    case "set_identity": identity = String(a.id); return null;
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
const go = params.get("go");
if (go) {
  // Clicks each button as soon as it is on screen and enabled.
  const steps = go === "Analizando" ? ["Analizar", "Iniciar análisis"]
    : go === "Mapa" ? ["Ver mapa por grupos"]
    : go === "Confirmar" ? ["Duplicados", "Seleccionar copias sugeridas", "Revisar selección"] : [go];
  const next = () => {
    const b = [...document.querySelectorAll("button")].find((x) => x.textContent?.trim() === steps[0] && !x.disabled);
    if (b) { b.click(); steps.shift(); }
    if (steps.length) window.setTimeout(next, 30);
  };
  next();
}
