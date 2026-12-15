import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Icon, type IconName } from "../Icon";
import { api, errorText, type Change } from "../lib/api";
import { clock, count } from "../lib/format";
import { NoResults, PageHead, placePath, useApp } from "../ui";

const ROOT_ICON: Record<string, IconName> = {
  Descargas: "downloads", "Vídeos": "videos", "Imágenes": "images", Documentos: "documents", Escritorio: "desktop", "Música": "audio",
};

export default function Tracker() {
  const { status, notify, rescan } = useApp();
  const [changes, setChanges] = useState<Change[]>([]);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    const load = () => api.changes().then(setChanges, () => undefined);
    void load();
    const off = listen("watch-change", () => void load());
    return () => void off.then((un) => un());
  }, []);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const watching = status.watching;
  const roots = status.roots;

  const toggle = async () => {
    setBusy(true);
    try {
      await api.setWatch(!watching);
      notify(watching ? "Seguimiento en pausa." : "Seguimiento activo. Solo se registran cambios; no se toca ningún archivo.");
    } catch (e) {
      notify(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page fit">
      <PageHead title="Observa qué cambia en tus carpetas." sub="Seguimiento del índice · No realiza cambios sobre archivos." />
      <section className="panel banner" style={{ flexDirection: "row", padding: "16px 20px" }}>
        <Icon name="watcher" size={30} />
        <div className="grow">
          <h2 className="panel-title">{watching ? "Seguimiento activo" : "Seguimiento pausado"}</h2>
          <p className="note">{watching ? "Los cambios en las carpetas analizadas aparecen aquí al momento." : "Actívalo cuando quieras saber qué cambia desde el último análisis."}</p>
        </div>
        <button className="btn btn-primary btn-wide" disabled={busy} onClick={toggle}>
          <Icon name={watching ? "pause" : "play"} />{watching ? "Pausar seguimiento" : "Activar seguimiento"}
        </button>
      </section>
      <div className="cols cols-sidebar" style={{ gridTemplateColumns: "minmax(280px, 31%) 1fr" }}>
        <section className="panel" aria-labelledby="watched-title">
          <h2 className="panel-title" id="watched-title">Carpetas observadas</h2>
          <div className="list-rows">
            {roots.map((r) => (
              <div key={r.display} className="list-row" style={{ padding: "13px 0" }} title={r.display}>
                <Icon name={ROOT_ICON[r.label] ?? "folder"} size={22} />
                <strong className="grow" style={{ fontSize: 16 }}>{r.label}</strong>
                <span className="muted">Incluida</span>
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
            {!changes.length && <p className="note" style={{ padding: 16 }}>{watching ? "Sin cambios desde que se activó el seguimiento." : "No hay cambios registrados."}</p>}
          </div>
          <div className="spread">
            <span className="note">{status.stale ? "El índice está desactualizado: vuelve a analizar para ver cifras exactas." : "El índice coincide con el último análisis."}</span>
            <button className="btn btn-primary btn-wide" onClick={rescan}><Icon name="refresh" />Actualizar índice</button>
          </div>
        </section>
      </div>
    </div>
  );
}
