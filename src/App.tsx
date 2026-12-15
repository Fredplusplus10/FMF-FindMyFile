import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon, type IconName } from "./Icon";
import { api, errorText, type Plan, type Progress, type ScanEnd, type Status } from "./lib/api";
import { logoOf } from "./lib/brandFiles";
import { count } from "./lib/format";
import { applyIdentity, findIdentity, type Identity } from "./lib/identity";
import { Ctx, type AppCtx, type NavOpts, type View } from "./ui";
import Selection from "./views/Selection";
import Scanning from "./views/Scanning";
import Overview from "./views/Overview";
import Search from "./views/Search";
import Duplicates from "./views/Duplicates";
import Similar from "./views/Similar";
import Organize from "./views/Organize";
import Tracker from "./views/Tracker";
import History from "./views/History";
import Settings from "./views/Settings";
import Confirm from "./views/Confirm";

const TABS: { id: View; label: string; icon: IconName }[] = [
  { id: "overview", label: "Resumen", icon: "overview" },
  { id: "search", label: "Buscar", icon: "search" },
  { id: "duplicates", label: "Duplicados", icon: "duplicates" },
  { id: "similar", label: "Similares", icon: "similar" },
  { id: "organize", label: "Organizar", icon: "organize" },
  { id: "tracker", label: "Rastreador", icon: "watcher" },
  { id: "history", label: "Historial", icon: "history" },
  { id: "settings", label: "Ajustes", icon: "settings" },
];

type Screen = { kind: "view" } | { kind: "select" } | { kind: "scan" } | { kind: "confirm"; plan: Plan; from: View };
interface Toast { message: string; failed: boolean }

export default function App({ savedIdentity }: { savedIdentity: Identity }) {
  const [view, setView] = useState<View>("overview");
  const [screen, setScreen] = useState<Screen>({ kind: "view" });
  const [nav, setNav] = useState<NavOpts>({});
  const [status, setStatus] = useState<Status | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [version, setVersion] = useState(0);
  const [toast, setToast] = useState<Toast | null>(null);
  const [identity, setIdentity] = useState(savedIdentity);
  const [seenNotices, setSeenNotices] = useState(0);
  const toastTimer = useRef<number | undefined>(undefined);

  const show = useCallback((next: Toast) => {
    setToast(next);
    window.clearTimeout(toastTimer.current);
    // Errors stay until they are closed.
    if (!next.failed) toastTimer.current = window.setTimeout(() => setToast(null), 7000);
  }, []);
  const notify = useCallback((message: string) => show({ message, failed: false }), [show]);
  const fail = useCallback((e: unknown) => show({ message: errorText(e), failed: true }), [show]);

  const refreshStatus = useCallback(() => api.status().then(setStatus, fail), [fail]);
  const refresh = useCallback(() => { setVersion((v) => v + 1); void refreshStatus(); }, [refreshStatus]);

  useEffect(() => {
    api.status().then((s) => {
      setStatus(s);
      if (s.busy === "scan") setScreen({ kind: "scan" });
      else if (!s.has_results) setScreen({ kind: "select" });
    }, fail);
    const off = [
      listen<Progress>("scan-progress", (e) => setProgress(e.payload)),
      listen<ScanEnd>("scan-finished", (e) => {
        void api.status().then((s) => {
          setStatus(s);
          setProgress(null);
          if (e.payload.status === "done") {
            setVersion((v) => v + 1);
            setNav({});
            setView("overview");
            setScreen({ kind: "view" });
            return;
          }
          if (e.payload.status === "cancelled") notify("Análisis cancelado. No se ha modificado ningún archivo.");
          else fail(`El análisis ha fallado: ${e.payload.detail}. No se ha modificado ningún archivo.`);
          setScreen(s.has_results ? { kind: "view" } : { kind: "select" });
        }, fail);
      }),
      listen("watch-change", () => void refreshStatus()),
    ];
    return () => off.forEach((p) => void p.then((un) => un()));
  }, [notify, fail, refreshStatus]);

  const ctx: AppCtx = useMemo(() => ({
    status,
    version,
    nav,
    go: (v, opts = {}) => { setNav(opts); setView(v); setScreen({ kind: "view" }); },
    review: (plan, from) => setScreen({ kind: "confirm", plan, from }),
    analyze: () => setScreen(status?.busy === "scan" ? { kind: "scan" } : { kind: "select" }),
    rescan: () => {
      const ids = status?.selected ?? [];
      if (!ids.length) { setScreen({ kind: "select" }); return; }
      api.startScan(ids).then(() => { setScreen({ kind: "scan" }); void refreshStatus(); }, fail);
    },
    notify,
    fail,
    reveal: (place) => void api.reveal(place).catch(fail),
    refresh,
    identity,
    setIdentity: (id) => {
      const next = findIdentity(id);
      applyIdentity(next);
      setIdentity(next);
      api.setIdentity(next.id).catch((e: unknown) => fail(`La identidad se usa ahora, pero no se guardó: ${errorText(e)}`));
    },
  }), [status, version, nav, identity, notify, fail, refresh, refreshStatus]);

  const activeTab: View = screen.kind === "confirm" ? screen.from : screen.kind === "view" ? view : "overview";
  const notices = status?.notices.slice(seenNotices) ?? [];

  let body;
  if (screen.kind === "select") body = <Selection onStarted={() => { setScreen({ kind: "scan" }); void refreshStatus(); }} />;
  else if (screen.kind === "scan") body = <Scanning progress={progress ?? status?.progress ?? null} />;
  else {
    const views: Record<View, ReactNode> = {
      overview: <Overview />, search: <Search />, duplicates: <Duplicates />, similar: <Similar />,
      organize: <Organize />, tracker: <Tracker />, history: <History />, settings: <Settings />,
    };
    // The view stays mounted behind the confirmation, so going back keeps the selection.
    body = (
      <>
        <div className={screen.kind === "confirm" ? "behind" : "shown"}>{views[view]}</div>
        {screen.kind === "confirm" && <Confirm key={screen.plan.id} plan={screen.plan} onBack={() => setScreen({ kind: "view" })} />}
      </>
    );
  }

  return (
    <Ctx.Provider value={ctx}>
      <div className="app">
        <header className="topbar">
          <div className="brand"><img src={logoOf(identity.id)} alt="FindMyFile" /></div>
          <nav className="nav" aria-label="Secciones">
            {TABS.map((t) => (
              <button key={t.id} className="nav-tab" aria-current={activeTab === t.id ? "page" : undefined} onClick={() => ctx.go(t.id)}>
                <Icon name={t.icon} size={17} />{t.label}
              </button>
            ))}
          </nav>
          <button className="btn btn-primary" onClick={ctx.analyze}><Icon name="scan" />Analizar</button>
        </header>
        <main className="main">
          {notices.length > 0 && (
            <div className="notices" role="status">
              <Icon name="warning" />
              <div className="grow">{notices.map((n) => <p key={n} className="note">{n}</p>)}</div>
              <button className="link-btn" onClick={() => setSeenNotices(status?.notices.length ?? 0)}>Entendido</button>
            </div>
          )}
          {body}
        </main>
        <footer className="statusbar">
          <span>{statusLine(status)}</span>
          <span>FindMyFile 0.3.0{status?.write_block ? " · solo consulta" : ""} · local, sin conexión</span>
        </footer>
        {toast && (
          <div className="toast" role={toast.failed ? "alert" : "status"}>
            <Icon name={toast.failed ? "warning" : "check"} />
            <span className="grow">{toast.message}</span>
            <button className="link-btn" onClick={() => setToast(null)}>Cerrar</button>
          </div>
        )}
      </div>
    </Ctx.Provider>
  );
}

function statusLine(s: Status | null) {
  if (!s) return "Cargando…";
  if (s.busy === "scan") return "Análisis en curso · los archivos no se modifican";
  if (s.busy === "change") return "Aplicando los cambios que aprobaste";
  if (!s.has_results) return "Sin análisis todavía";
  const n = s.roots.length;
  const base = `${count(n)} ${n === 1 ? "carpeta analizada" : "carpetas analizadas"}`;
  if (s.stale) return <><strong>Hay cambios desde el último análisis</strong> · {base}</>;
  return <>{base}{s.watched.length ? " · seguimiento activo" : ""}</>;
}
