// Shared screen pieces and the app-wide context (navigation, refresh, messages).
import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { Icon, type IconName } from "./Icon";
import { errorText, type FileEntry, type Plan, type Root, type Status } from "./lib/api";

export type View = "overview" | "search" | "duplicates" | "similar" | "organize" | "tracker" | "history" | "settings";
export interface NavOpts { root?: number | null; group?: number; file?: number }

export interface AppCtx {
  status: Status | null;
  /** Bumps whenever scan results change, so views reload their data. */
  version: number;
  nav: NavOpts;
  go: (view: View, opts?: NavOpts) => void;
  review: (plan: Plan, from: View) => void;
  analyze: () => void;
  rescan: () => void;
  notify: (message: string) => void;
}

export const Ctx = createContext<AppCtx | null>(null);
export function useApp(): AppCtx {
  const c = useContext(Ctx);
  if (!c) throw new Error("useApp outside provider");
  return c;
}

/** Loads data for a view and reloads when `deps` change. Errors become readable text. */
export function useLoad<T>(load: () => Promise<T>, deps: unknown[]): { data: T | null; error: string | null; reload: () => void } {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let live = true;
    load().then(
      (d) => { if (live) { setData(d); setError(null); } },
      (e: unknown) => { if (live) setError(errorText(e)); },
    );
    return () => { live = false; };
  }, [...deps, tick]);
  return { data, error, reload: () => setTick((t) => t + 1) };
}

export function PageHead({ title, sub }: { title: string; sub: ReactNode }) {
  return (
    <header className="page-head">
      <h1>{title}</h1>
      <p>{sub}</p>
    </header>
  );
}

export function ErrorBox({ message }: { message: string }) {
  return (
    <div className="error" role="alert">
      <Icon name="warning" />
      <span>{message}</span>
    </div>
  );
}

export function Empty({ icon, title, text, action }: { icon: IconName; title: string; text: string; action?: ReactNode }) {
  return (
    <div className="empty">
      <Icon name={icon} size={40} />
      <h2>{title}</h2>
      <p>{text}</p>
      {action}
    </div>
  );
}

/** Shown by every results screen before the first analysis. */
export function NoResults() {
  const { analyze } = useApp();
  return (
    <Empty
      icon="scan"
      title="Todavía no hay resultados"
      text="Elige qué carpetas analizar. El análisis solo lee los archivos: no cambia nada."
      action={<button className="btn btn-primary" onClick={analyze}><Icon name="scan" />Analizar carpetas</button>}
    />
  );
}

/** "Descargas / Archivos": root label plus the sub-folders, without the file name. */
export function place(f: Pick<FileEntry, "display" | "root">, roots: Root[]): string {
  const root = roots[f.root];
  if (!root) return f.display;
  const rel = f.display.slice(root.display.length).split(/[\\/]/).filter(Boolean);
  rel.pop();
  return [root.label, ...rel].join(" / ");
}

/** Same as `place`, for a bare path: the longest scanned root that contains it, else its last folders. */
export function placePath(path: string, roots: Root[]): string {
  const low = path.toLowerCase();
  const root = roots
    .filter((r) => low.startsWith(r.display.toLowerCase()) && /^([\\/]|$)/.test(path.slice(r.display.length)))
    .sort((a, b) => b.display.length - a.display.length)[0];
  const parts = (root ? path.slice(root.display.length) : path).split(/[\\/]/).filter(Boolean);
  parts.pop();
  return root ? [root.label, ...parts].join(" / ") : parts.slice(-2).join(" / ");
}

export const KEEP_REASON: Record<string, string> = {
  outside_downloads: "Fuera de Descargas · conservación sugerida",
  oldest: "Copia más antigua · conservación sugerida",
};
