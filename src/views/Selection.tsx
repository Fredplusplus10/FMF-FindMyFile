import { useEffect, useState } from "react";
import { Icon, type IconName } from "../Icon";
import { api, errorText, type Candidate } from "../lib/api";
import { count } from "../lib/format";
import { ErrorBox, PageHead, useApp } from "../ui";

export default function Selection({ onStarted }: { onStarted: () => void }) {
  const { status } = useApp();
  const [candidates, setCandidates] = useState<Candidate[]>([]);
  const [chosen, setChosen] = useState<Set<number>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api.candidates().then((list) => {
      setCandidates(list);
      const previous = status?.selected ?? [];
      setChosen(new Set(previous.length ? previous : list.filter((c) => c.default_selected).map((c) => c.id)));
    }, (e: unknown) => setError(errorText(e)));
    // Only on open: later status updates must not reset the user's choice.
  }, []);

  const toggle = (id: number) => setChosen((s) => {
    const next = new Set(s);
    if (next.has(id)) next.delete(id); else next.add(id);
    return next;
  });

  const add = async () => {
    try {
      const c = await api.pickFolder();
      if (!c) return;
      setCandidates((list) => (list.some((x) => x.id === c.id) ? list : [...list, c]));
      setChosen((s) => new Set(s).add(c.id));
    } catch (e) {
      setError(errorText(e));
    }
  };

  const start = async () => {
    setBusy(true);
    try {
      await api.startScan([...chosen].sort((a, b) => a - b));
      onStarted();
    } catch (e) {
      setError(errorText(e));
      setBusy(false);
    }
  };

  return (
    <div className="page fit">
      <PageHead title="¿Qué carpetas quieres analizar?" sub="El análisis examina archivos sin modificarlos." />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-inspector" style={{ gridTemplateColumns: "1fr minmax(300px, 32%)" }}>
        <section className="panel" aria-labelledby="sel-title">
          <h2 className="panel-title" id="sel-title">Seleccionar carpetas</h2>
          <div className="list-rows grow">
            {candidates.map((c) => (
              <label key={c.id} className="list-row" style={{ cursor: "pointer", padding: "14px 4px" }}>
                <input type="checkbox" checked={chosen.has(c.id)} onChange={() => toggle(c.id)} style={{ width: 20, height: 20 }} />
                <Icon name={c.icon as IconName} size={26} />
                <span className="grow">
                  <span className="option-title" style={{ display: "block" }}>{c.label}</span>
                  <span className="option-sub path">{c.path}</span>
                </span>
              </label>
            ))}
            {!candidates.length && !error && <p className="note">No se encontraron carpetas del sistema. Añade una carpeta para empezar.</p>}
          </div>
          <div>
            <button className="btn btn-wide" onClick={add}><Icon name="plus" />Añadir carpeta</button>
          </div>
        </section>
        <aside className="panel" aria-labelledby="scope-title">
          <h2 className="panel-title" id="scope-title">Alcance del análisis</h2>
          <div className="metric">{count(chosen.size)} {chosen.size === 1 ? "carpeta" : "carpetas"}</div>
          <div className="stack grow" style={{ gap: 8 }}>
            <strong style={{ fontSize: 16 }}>Exclusiones predeterminadas</strong>
            <span className="muted">Sistema y enlaces simbólicos</span>
            <span className="muted">Archivos no disponibles o solo en la nube</span>
            <span className="muted">Control de versiones y dependencias (.git, node_modules)</span>
            <span className="muted">La caché de borrado de FindMyFile</span>
          </div>
          <button className="btn btn-primary btn-block" disabled={!chosen.size || busy} onClick={start}>
            <Icon name="scan" />{busy ? "Iniciando…" : "Iniciar análisis"}
          </button>
        </aside>
      </div>
    </div>
  );
}
