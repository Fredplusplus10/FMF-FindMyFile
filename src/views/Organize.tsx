import { useEffect, useState } from "react";
import { Icon } from "../Icon";
import { api, errorText } from "../lib/api";
import { count } from "../lib/format";
import { ErrorBox, NoResults, PageHead, placePath, useApp, useLoad } from "../ui";

export default function Organize() {
  const { status, version, review, notify } = useApp();
  const { data, error } = useLoad(api.organize, [version]);
  const [chosen, setChosen] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  useEffect(() => { setChosen(new Set()); }, [data]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const moves = data?.moves ?? [];
  const ready = moves.filter((m) => !m.conflict);
  const conflicts = moves.length - ready.length;
  const name = (path: string) => path.split(/[\\/]/).pop() ?? path;
  const toggle = (id: number) => setChosen((s) => {
    const next = new Set(s);
    if (next.has(id)) next.delete(id); else next.add(id);
    return next;
  });

  const submit = async () => {
    setBusy(true);
    try {
      review(await api.organizePlan([...chosen]), "organize");
    } catch (e) {
      notify(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page fit">
      <PageHead title="Ordena sin perder el control." sub="Prepara un plan de movimientos. Los archivos no se modifican hasta que lo apruebes." />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-sidebar" style={{ gridTemplateColumns: "minmax(300px, 32%) 1fr" }}>
        <section className="panel" aria-labelledby="rec-title">
          <h2 className="panel-title" id="rec-title">Recomendaciones</h2>
          <div className="list-rows grow">
            {data?.recommendations.map((r) => (
              <div key={r.title} className="list-row" style={{ alignItems: "flex-start" }}>
                <Icon name="arrow" />
                <div><strong>{r.title}</strong><p className="note" style={{ marginTop: 2 }}>{r.detail}</p></div>
              </div>
            ))}
            {data && !data.recommendations.length && <p className="note">No hay recomendaciones: tus carpetas ya están en orden.</p>}
          </div>
          <div className="stack" style={{ gap: 6 }}>
            <div className="caps">Cómo decide el destino</div>
            <p className="note">Solo archivos sueltos en Descargas y Escritorio. Capturas a Imágenes/Capturas, fotos y vídeos por año, facturas, contratos y nóminas a Documentos, instaladores a Descargas/Instaladores.</p>
            <p className="note">Si ya existe un archivo con el mismo nombre en el destino, se marca como conflicto: nunca se sobrescribe.</p>
          </div>
        </section>
        <section className="panel" aria-labelledby="prev-title">
          <div className="spread">
            <h2 className="panel-title" id="prev-title">Vista previa · {count(moves.length)} movimientos</h2>
            {ready.length > 0 && (
              <button className="btn btn-sm" onClick={() => setChosen(chosen.size === ready.length ? new Set() : new Set(ready.map((m) => m.file)))}>
                {chosen.size === ready.length ? "Quitar selección" : "Seleccionar todos los preparados"}
              </button>
            )}
          </div>
          <div className="table-wrap grow">
            <table className="table">
              <thead><tr><th style={{ width: 44 }}><span className="sr-only">Incluir</span></th><th>Archivo</th><th>Origen</th><th>Destino</th><th>Estado</th></tr></thead>
              <tbody>
                {moves.map((m) => (
                  <tr key={m.file} aria-selected={chosen.has(m.file)}>
                    <td>
                      <input type="checkbox" aria-label={`Incluir ${name(m.from)}`} disabled={!!m.conflict} checked={chosen.has(m.file)}
                        onChange={() => toggle(m.file)} style={{ width: 18, height: 18 }} />
                    </td>
                    <td className="name"><span className="row"><Icon name="files" size={18} /><span className="trunc" style={{ maxWidth: 220 }}>{name(m.from)}</span></span></td>
                    <td className="trunc" style={{ maxWidth: 170 }} title={m.from}>{placePath(m.from, status.roots)}</td>
                    <td>
                      <div className="trunc" style={{ maxWidth: 260 }} title={m.to_display}>{placePath(m.to_display, status.roots)}</div>
                      <div className="muted" style={{ fontSize: 12.5 }}>{m.reason}</div>
                    </td>
                    <td>{m.conflict ? <span title={m.conflict}>Conflicto</span> : "Preparado"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {data && !moves.length && <p className="note" style={{ padding: 16 }}>No hay archivos sueltos que mover en Descargas ni en Escritorio.</p>}
          </div>
          <div className="spread">
            <strong>{count(ready.length)} movimientos preparados · {count(conflicts)} {conflicts === 1 ? "conflicto" : "conflictos"} por resolver</strong>
            <button className="btn btn-primary btn-wide" disabled={!chosen.size || busy} onClick={submit}>
              <Icon name="arrow" />Revisar movimientos ({count(chosen.size)})
            </button>
          </div>
        </section>
      </div>
    </div>
  );
}
