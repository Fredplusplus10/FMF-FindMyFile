import { useEffect, useState } from "react";
import { Icon, CATEGORY_ICON } from "../Icon";
import { api, errorText, type FileRow, type Page } from "../lib/api";
import { bytes, count, date, folderOf } from "../lib/format";
import { ErrorBox, NoResults, PageHead, place, useApp } from "../ui";

const STATUS: Record<string, string> = { keep: "Conservar", duplicate: "Duplicado", similar: "Similar", unique: "Único" };
const MATCH: Record<string, string> = {
  keep: "Contenido idéntico verificado · copia que se conserva",
  duplicate: "Contenido idéntico verificado",
  similar: "Nombre parecido, contenido distinto",
  unique: "Sin copias en las carpetas analizadas",
};
const TYPES: [string, string][] = [
  ["", "Todos los tipos"], ["image", "Imágenes"], ["video", "Vídeos"], ["audio", "Audio"], ["document", "Documentos"],
  ["spreadsheet", "Hojas de cálculo"], ["presentation", "Presentaciones"], ["archive", "Comprimidos"],
  ["installer", "Instaladores"], ["code", "Código"], ["other", "Otros"],
];

export default function Search() {
  const { status, version, go, notify } = useApp();
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const [page, setPage] = useState(0);
  const [result, setResult] = useState<Page<FileRow> | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<FileRow | null>(null);

  useEffect(() => {
    if (!status?.has_results) return;
    let live = true;
    const t = window.setTimeout(() => {
      api.files(query, category || null, page).then((r) => { if (live) { setResult(r); setError(null); } }, (e: unknown) => live && setError(errorText(e)));
    }, 150);
    return () => { live = false; window.clearTimeout(t); };
  }, [query, category, page, version, status?.has_results]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const roots = status.roots;
  const pages = result ? Math.max(1, Math.ceil(result.total / result.page_size)) : 1;

  return (
    <div className="page fit">
      <PageHead title="Encuentra cualquier archivo." sub="Busca por nombre, extensión o ubicación dentro del índice analizado." />
      <section className="panel" style={{ flexDirection: "row", alignItems: "center", gap: 16 }}>
        <Icon name="search" size={26} />
        <label className="sr-only" htmlFor="q">Buscar archivos</label>
        <input id="q" className="input grow" placeholder="Nombre, extensión o carpeta" value={query} autoFocus
          onChange={(e) => { setQuery(e.target.value); setPage(0); }} />
        <label className="sr-only" htmlFor="type">Tipo de archivo</label>
        <select id="type" className="select" value={category} onChange={(e) => { setCategory(e.target.value); setPage(0); }}>
          {TYPES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
        </select>
      </section>
      {error && <ErrorBox message={error} />}
      <div className="cols cols-inspector" style={{ gridTemplateColumns: "1fr minmax(300px, 30%)" }}>
        <section className="panel" aria-labelledby="res-title">
          <div className="spread">
            <h2 className="panel-title" id="res-title">Resultados · {result ? `${count(result.total)} archivos` : "cargando…"}</h2>
            {pages > 1 && (
              <div className="row">
                <button className="btn btn-sm" disabled={page === 0} onClick={() => setPage((p) => p - 1)}><Icon name="back" size={16} />Anterior</button>
                <span className="muted num">{page + 1} / {pages}</span>
                <button className="btn btn-sm" disabled={page + 1 >= pages} onClick={() => setPage((p) => p + 1)}>Siguiente<Icon name="arrow" size={16} /></button>
              </div>
            )}
          </div>
          <div className="table-wrap">
            <table className="table">
              <thead><tr><th>Archivo</th><th>Ubicación</th><th>Tamaño</th><th>Estado</th></tr></thead>
              <tbody>
                {result?.items.map((f) => (
                  <tr key={f.id} className="clickable" aria-selected={picked?.id === f.id} onClick={() => setPicked(f)}>
                    <td>
                      <button className="row link-btn name" style={{ textDecoration: "none" }} onClick={() => setPicked(f)}>
                        <Icon name={CATEGORY_ICON[f.category] ?? "files"} size={18} /><span className="trunc" style={{ maxWidth: 280 }}>{f.name}</span>
                      </button>
                    </td>
                    <td className="trunc" style={{ maxWidth: 240 }}>{place(f, roots)}</td>
                    <td className="num">{bytes(f.size)}</td>
                    <td>{STATUS[f.status]}</td>
                  </tr>
                ))}
              </tbody>
            </table>
            {result && !result.items.length && <p className="note" style={{ padding: 16 }}>Ningún archivo coincide con la búsqueda.</p>}
          </div>
        </section>
        <aside className="panel" aria-labelledby="detail-title">
          <h2 className="panel-title" id="detail-title">Detalle del archivo</h2>
          {!picked ? <p className="note">Selecciona un resultado para ver su ubicación exacta.</p> : (
            <>
              <div className="row" style={{ gap: 16 }}>
                <Icon name={CATEGORY_ICON[picked.category] ?? "files"} size={44} />
                <div className="grow"><div className="panel-title path">{picked.name}</div>
                  <div className="muted">{bytes(picked.size)} · modificado el {date(picked.modified)}</div></div>
              </div>
              <div><div className="caps">Ubicación</div><div className="path" style={{ fontSize: 15, marginTop: 4 }}>{folderOf(picked.display)}</div></div>
              <div><div className="caps">Coincidencia</div>
                <div className="row" style={{ marginTop: 6, fontWeight: 650 }}>
                  <Icon name={picked.status === "unique" ? "files" : picked.status === "similar" ? "similar" : "check"} />{MATCH[picked.status]}
                </div></div>
              <div className="stack" style={{ marginTop: "auto" }}>
                <button className="btn btn-block" onClick={() => api.reveal(picked.id).catch((e: unknown) => notify(errorText(e)))}>
                  <Icon name="reveal" />Abrir ubicación
                </button>
                {picked.group !== null && (
                  <button className="btn btn-primary btn-block" onClick={() => go("duplicates", { group: picked.group ?? undefined })}>
                    <Icon name="duplicates" />Ver grupo de duplicados
                  </button>
                )}
                {picked.status === "similar" && (
                  <button className="btn btn-primary btn-block" onClick={() => go("similar", { file: picked.id })}><Icon name="similar" />Ver similares</button>
                )}
              </div>
            </>
          )}
        </aside>
      </div>
    </div>
  );
}
