import { useEffect, useState } from "react";
import { Icon, fileIcon, type IconName } from "../Icon";
import { api, errorText, type FileRow, type FileStatus, type Page } from "../lib/api";
import { bytes, count, date, folderOf } from "../lib/format";
import { ErrorBox, NoResults, PageHead, Pager, place, useApp } from "../ui";

const STATUS: Record<FileStatus, { label: string; match: string; icon: IconName }> = {
  keep: { label: "Conservar", match: "Contenido idéntico verificado · copia que se conserva", icon: "keep" },
  duplicate: { label: "Duplicado", match: "Contenido idéntico verificado", icon: "duplicates" },
  similar: { label: "Similar", match: "Nombre parecido, contenido distinto", icon: "similar" },
  linked: { label: "Enlace físico", match: "Otro nombre del mismo archivo: no ocupa espacio aparte", icon: "copies" },
  unverified: { label: "Sin verificar", match: "No se pudo leer o cambió durante el análisis", icon: "warning" },
  unique: { label: "Único", match: "Sin copias en las carpetas analizadas", icon: "files" },
};
const TYPES: [string, string][] = [
  ["", "Todos los tipos"], ["image", "Imágenes"], ["video", "Vídeos"], ["audio", "Audio"], ["document", "Documentos"],
  ["spreadsheet", "Hojas de cálculo"], ["presentation", "Presentaciones"], ["archive", "Comprimidos"],
  ["installer", "Instaladores"], ["code", "Código"], ["other", "Otros"],
];

export default function Search() {
  const { status, version, go, reveal } = useApp();
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("");
  const [root, setRoot] = useState("");
  const [page, setPage] = useState(0);
  const [result, setResult] = useState<Page<FileRow> | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<FileRow | null>(null);

  useEffect(() => { setPicked(null); setPage(0); }, [version]);
  useEffect(() => {
    if (!status?.has_results) return;
    let live = true;
    const t = window.setTimeout(() => {
      api.files(query, category || null, root === "" ? null : Number(root), page).then(
        (r) => { if (live) { setResult(r); setError(null); } }, (e: unknown) => { if (live) setError(errorText(e)); });
    }, 150);
    return () => { live = false; window.clearTimeout(t); };
  }, [query, category, root, page, version, status?.has_results]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const roots = status.roots;

  return (
    <div className="page fit">
      <PageHead title="Encuentra cualquier archivo." sub="Busca por nombre, extensión o ubicación dentro del índice analizado." />
      <section className="panel actions" style={{ gap: 16, padding: "18px 20px" }}>
        <Icon name="search" size={26} />
        <label className="sr-only" htmlFor="q">Buscar archivos</label>
        <input id="q" className="input grow" placeholder="Nombre, extensión o carpeta" value={query} autoFocus
          onChange={(e) => { setQuery(e.target.value); setPage(0); }} />
        <Icon name="filter" size={20} />
        <label className="sr-only" htmlFor="folder">Carpeta</label>
        <select id="folder" className="select" value={root} onChange={(e) => { setRoot(e.target.value); setPage(0); }}>
          <option value="">Todas las carpetas</option>
          {roots.map((r, i) => <option key={i} value={i}>{r.label}</option>)}
        </select>
        <label className="sr-only" htmlFor="type">Tipo de archivo</label>
        <select id="type" className="select" value={category} onChange={(e) => { setCategory(e.target.value); setPage(0); }}>
          {TYPES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
        </select>
      </section>
      {error && <ErrorBox message={error} />}
      <div className="cols cols-detail">
        <section className="panel" aria-labelledby="res-title">
          <div className="spread wrap">
            <h2 className="panel-title" id="res-title" aria-live="polite">Resultados · {result ? `${count(result.total)} archivos` : "cargando…"}</h2>
            {result && <Pager page={page} total={result.total} onPage={setPage} />}
          </div>
          <div className="table-wrap">
            <table className="table">
              <thead><tr><th>Archivo</th><th>Ubicación</th><th>Tamaño</th><th>Estado</th></tr></thead>
              <tbody>
                {result?.items.map((f) => (
                  <tr key={f.id} className="clickable" aria-selected={picked?.id === f.id} onClick={() => setPicked(f)}>
                    <td>
                      <button className="row link-btn plain name" aria-pressed={picked?.id === f.id}>
                        <Icon name={fileIcon(f)} size={18} /><span className="trunc" style={{ maxWidth: 280 }}>{f.name}</span>
                      </button>
                    </td>
                    <td className="trunc" style={{ maxWidth: 240 }}>{place(f, roots)}</td>
                    <td className="num">{bytes(f.size)}</td>
                    <td>{STATUS[f.status].label}</td>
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
                <Icon name={fileIcon(picked)} size={44} />
                <div className="grow"><div className="panel-title path">{picked.name}</div>
                  <div className="muted">{bytes(picked.size)} · modificado el {date(picked.modified)}</div></div>
              </div>
              <div><div className="caps">Ubicación</div><div className="path" style={{ fontSize: 15, marginTop: 4 }}>{folderOf(picked.display)}</div></div>
              <div><div className="caps">Coincidencia</div>
                <div className="row" style={{ marginTop: 6, fontWeight: 650 }}><Icon name={STATUS[picked.status].icon} />{STATUS[picked.status].match}</div></div>
              <div className="stack" style={{ marginTop: "auto" }}>
                <button className="btn btn-block" onClick={() => reveal({ kind: "file", id: picked.id })}><Icon name="reveal" />Abrir ubicación</button>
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
