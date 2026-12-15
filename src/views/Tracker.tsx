import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon } from "../Icon";
import { api, type Change } from "../lib/api";
import { clock, count } from "../lib/format";
import { ErrorBox, NoResults, PageHead, placePath, rootIcon, useApp } from "../ui";

export default function Tracker() {
  const { status, notify, fail, rescan } = useApp();
  const [changes, setChanges] = useState<Change[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const load = () => api.changes().then(setChanges, fail);
    void load();
    const off = listen("watch-change", () => void load());
    return () => void off.then((un) => un());
  }, [fail]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const { roots, watched } = status;
  const watching = watched.length > 0;

  const toggle = async () => {
    setBusy(true);
    await api.setWatch(!watching).then(
      () => notify(watching ? "Seguimiento en pausa." : "Seguimiento activo. Solo se registran cambios; no se toca ningún archivo."), fail);
    setBusy(false);
  };
  // Never claims that the index matches the disk: it only knows what it has been told.
  const state = status.stale ? "Hay cambios desde el último análisis: vuelve a analizar para ver cifras exactas."
    : watching ? "Sin cambios detectados en las carpetas observadas."
      : "Sin seguimiento: puede haber cambios que no se han registrado.";

  return (
    <div className="page fit">
      <PageHead title="Observa qué cambia en tus carpetas." sub="Seguimiento del índice · No realiza cambios sobre archivos." />
      <section className="panel banner" style={{ padding: "16px 20px" }}>
        <Icon name="watcher" size={30} />
        <div className="grow">
          <h2 className="panel-title">{watching ? "Seguimiento activo" : "Seguimiento pausado"}</h2>
          <p className="note">{watching ? "Los cambios en las carpetas observadas aparecen aquí." : "Actívalo cuando quieras saber qué cambia desde ahora."}</p>
        </div>
        <button className="btn btn-primary btn-wide" disabled={busy} onClick={toggle}>
          <Icon name={watching ? "pause" : "play"} />{watching ? "Pausar seguimiento" : "Activar seguimiento"}
        </button>
      </section>
      {status.tracker_warning && <ErrorBox message={status.tracker_warning} />}
      <div className="cols cols-narrow">
        <section className="panel" aria-labelledby="watched-title">
          <h2 className="panel-title" id="watched-title">Carpetas analizadas</h2>
          <div className="list-rows">
            {roots.map((r) => (
              <div key={r.display} className="list-row" style={{ padding: "13px 0" }} title={r.display}>
                <Icon name={rootIcon(r.label)} size={22} />
                <strong className="grow" style={{ fontSize: 16 }}>{r.label}</strong>
                <span className="muted">{watched.includes(r.display) ? "Observada" : watching ? "Sin observar" : "En pausa"}</span>
              </div>
            ))}
          </div>
        </section>
        <section className="panel" aria-labelledby="changes-title">
          <h2 className="panel-title" id="changes-title">Cambios detectados · {count(changes.length)}</h2>
          <div className="table-wrap grow">
            <table className="table">
              <thead><tr><th>Archivo</th><th>Carpeta</th><th>Cambio</th><th>Hora</th></tr></thead>
              <tbody>
                {changes.map((c, i) => (
                  <tr key={`${c.at}-${i}`}>
                    <td className="name"><span className="trunc" style={{ display: "block", maxWidth: 320 }} title={c.path}>{c.path.split(/[\\/]/).pop()}</span></td>
                    <td className="trunc" style={{ maxWidth: 200 }}>{placePath(c.path, roots) || "—"}</td>
                    <td>{c.kind}</td>
                    <td className="num">{clock(c.at)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {!changes.length && <p className="note" style={{ padding: 16 }}>No hay cambios registrados.</p>}
          </div>
          <div className="spread wrap">
            <span className="note" aria-live="polite">{state}</span>
            <button className="btn btn-primary btn-wide" onClick={rescan}><Icon name="refresh" />Actualizar índice</button>
          </div>
        </section>
      </div>
    </div>
  );
}
