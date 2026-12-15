import { useEffect, useState } from "react";
import { Icon, fileIcon } from "../Icon";
import { api } from "../lib/api";
import { count, plural } from "../lib/format";
import { ErrorBox, NoResults, PageHead, Pager, placePath, useApp, useLoad } from "../ui";

const name = (path: string) => path.split(/[\\/]/).pop() ?? path;

export default function Organize() {
  const { status, version, review, fail } = useApp();
  const [page, setPage] = useState(0);
  const ready = Boolean(status?.has_results);
  const { data, error } = useLoad(() => (ready ? api.organize(page) : Promise.resolve(null)), [page, version, ready]);
  const [chosen, setChosen] = useState<Set<number>>(new Set());
  const [busy, setBusy] = useState(false);
  useEffect(() => { setChosen(new Set()); setPage(0); }, [version]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const movable = data?.ready ?? [];
  // A destination may have been taken meanwhile: only what is still ready counts.
  const selected = movable.filter((id) => chosen.has(id));
  const total = data?.moves.total ?? 0;
  const conflicts = total - movable.length;
  const all = selected.length === movable.length;
  const toggle = (id: number) => setChosen((s) => {
    const next = new Set(s);
    if (!next.delete(id)) next.add(id);
    return next;
  });

  const submit = async () => {
    setBusy(true);
    await api.organizePlan(selected).then((plan) => review(plan, "organize"), fail);
    setBusy(false);
  };

  return (
    <div className="page fit">
      <PageHead title="Ordena sin perder el control." sub="Prepara un plan de movimientos. Los archivos no se modifican hasta que lo apruebes." />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-side">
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
          <div className="spread wrap">
            <h2 className="panel-title" id="prev-title">Vista previa · {plural(total, "movimiento")}</h2>
            {movable.length > 0 && (
              <button className="btn btn-sm" onClick={() => setChosen(all ? new Set() : new Set(movable))}>
                {all ? "Quitar selección" : `Seleccionar los ${count(movable.length)} preparados`}
              </button>
            )}
          </div>
          <div className="table-wrap grow">
            <table className="table">
              <thead><tr><th style={{ width: 44 }}><span className="sr-only">Incluir</span></th><th>Archivo</th><th>Origen</th><th>Destino</th><th>Estado</th></tr></thead>
              <tbody>
                {data?.moves.items.map((m) => (
                  <tr key={m.file} aria-selected={chosen.has(m.file)}>
                    <td>
                      <input type="checkbox" aria-label={`Incluir ${name(m.from)}`} disabled={!!m.conflict} checked={!m.conflict && chosen.has(m.file)}
                        onChange={() => toggle(m.file)} style={{ width: 18, height: 18 }} />
                    </td>
                    <td className="name"><span className="row"><Icon name={fileIcon({ name: m.from, category: m.category })} size={18} /><span className="trunc" style={{ maxWidth: 220 }} title={m.from}>{name(m.from)}</span></span></td>
                    <td className="trunc" style={{ maxWidth: 170 }} title={m.from}>{placePath(m.from, status.roots)}</td>
                    <td>
                      <div className="trunc" style={{ maxWidth: 260 }} title={m.to_display}>{placePath(m.to_display, status.roots)}</div>
                      <div className="muted" style={{ fontSize: 12.5 }}>{m.reason}</div>
                    </td>
                    <td>{m.conflict ? <>Conflicto<div className="muted" style={{ fontSize: 12.5 }}>{m.conflict}</div></> : "Preparado"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {data && !total && <p className="note" style={{ padding: 16 }}>No hay archivos sueltos que mover en Descargas ni en Escritorio.</p>}
          </div>
          <Pager page={page} total={total} onPage={setPage} />
          <div className="spread wrap">
            <strong>{plural(movable.length, "movimiento preparado", "movimientos preparados")} · {plural(conflicts, "conflicto")} por resolver</strong>
            <button className="btn btn-primary btn-wide" disabled={!selected.length || busy} onClick={submit}>
              <Icon name="arrow" />Revisar movimientos ({count(selected.length)})
            </button>
          </div>
        </section>
      </div>
    </div>
  );
}
