import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import logo from "../assets/brand/logo-mono.svg";
import { Icon, type IconName } from "./Icon";
import { api, errorText, type Plan, type Progress, type Status } from "./lib/api";
import { count } from "./lib/format";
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

export default function App() {
  const [view, setView] = useState<View>("overview");
  const [screen, setScreen] = useState<Screen>({ kind: "view" });
  const [nav, setNav] = useState<NavOpts>({});
  const [status, setStatus] = useState<Status | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [version, setVersion] = useState(0);
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<number | undefined>(undefined);

  const notify = useCallback((message: string) => {
    setToast(message);
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 7000);
  }, []);

  const refreshStatus = useCallback(() => api.status().then(setStatus, (e: unknown) => notify(errorText(e))), [notify]);

  useEffect(() => {
    api.status().then((s) => {
      setStatus(s);
      if (s.scanning) setScreen({ kind: "scan" });
      else if (!s.has_results) setScreen({ kind: "select" });
    }, (e: unknown) => notify(errorText(e)));
    const off = [
      listen<Progress>("scan-progress", (e) => setProgress(e.payload)),
      listen<boolean>("scan-finished", (e) => {
        void api.status().then((s) => {
          setStatus(s);
          setProgress(null);
          if (e.payload) {
            setVersion((v) => v + 1);
            setView("overview");
            setScreen({ kind: "view" });
          } else {
            notify("Análisis cancelado. No se ha modificado ningún archivo.");
            setScreen(s.has_results ? { kind: "view" } : { kind: "select" });
          }
        });
      }),
      listen("watch-change", () => void refreshStatus()),
    ];
    return () => off.forEach((p) => void p.then((un) => un()));
  }, [notify, refreshStatus]);

  const ctx: AppCtx = useMemo(() => ({
    status,
    version,
    nav,
    go: (v, opts = {}) => { setNav(opts); setView(v); setScreen({ kind: "view" }); },
    review: (plan, from) => setScreen({ kind: "confirm", plan, from }),
    analyze: () => setScreen(status?.scanning ? { kind: "scan" } : { kind: "select" }),
    rescan: () => {
      const ids = status?.selected ?? [];
      if (!ids.length) { setScreen({ kind: "select" }); return; }
      api.startScan(ids).then(() => { setScreen({ kind: "scan" }); void refreshStatus(); }, (e: unknown) => notify(errorText(e)));
    },
    notify,
  }), [status, version, nav, notify, refreshStatus]);

  const afterChange = () => { setVersion((v) => v + 1); void refreshStatus(); };
  const activeTab: View = screen.kind === "confirm" ? screen.from : screen.kind === "view" ? view : "overview";

  let body;
  if (screen.kind === "select") body = <Selection onStarted={() => { setScreen({ kind: "scan" }); void refreshStatus(); }} />;
  else if (screen.kind === "scan") body = <Scanning progress={progress ?? status?.progress ?? null} />;
  else if (screen.kind === "confirm") body = <Confirm plan={screen.plan} onBack={() => setScreen({ kind: "view" })} onDone={afterChange} />;
  else {
    const views: Record<View, ReactNode> = {
      overview: <Overview />, search: <Search />, duplicates: <Duplicates />, similar: <Similar />,
      organize: <Organize />, tracker: <Tracker />, history: <History onChange={afterChange} />, settings: <Settings />,
    };
    body = views[view];
  }

  return (
    <Ctx.Provider value={ctx}>
      <div className="app">
        <header className="topbar">
          <div className="brand"><img src={logo} alt="FindMyFile" /></div>
          <nav className="nav" aria-label="Secciones">
            {TABS.map((t) => (
              <button key={t.id} className="nav-tab" aria-current={activeTab === t.id ? "page" : undefined} onClick={() => ctx.go(t.id)}>
                <Icon name={t.icon} size={17} />{t.label}
              </button>
            ))}
          </nav>
          <button className="btn btn-primary" onClick={ctx.analyze}><Icon name="scan" />Analizar</button>
        </header>
        <main className="main">{body}</main>
        <footer className="statusbar">
          <span>{statusLine(status)}</span>
          <span>FindMyFile 0.3.0 · local, sin conexión</span>
        </footer>
        {toast && (
          <div className="toast" role="status">
            <Icon name="check" />
            <span className="grow">{toast}</span>
            <button className="link-btn" onClick={() => setToast(null)}>Cerrar</button>
          </div>
        )}
      </div>
    </Ctx.Provider>
  );
}

function statusLine(s: Status | null) {
  if (!s) return "Cargando…";
  if (s.scanning) return "Análisis en curso · los archivos no se modifican";
  if (!s.has_results) return "Sin análisis todavía";
  const n = s.roots.length;
  const base = `${count(n)} ${n === 1 ? "carpeta analizada" : "carpetas analizadas"}`;
  if (s.stale) return <><strong>Hay cambios desde el último análisis</strong> · {base}</>;
  return <>{base}{s.watching ? " · seguimiento activo" : ""}</>;
}
