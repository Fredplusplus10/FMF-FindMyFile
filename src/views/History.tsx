import { Fragment, useState } from "react";
import { Icon, type IconName } from "../Icon";
import { api, type HistoryRecord } from "../lib/api";
import { bytes, count, dateTime } from "../lib/format";
import { ErrorBox, PageHead, Pager, WriteBlock, useApp, useLoad } from "../ui";

const KIND: Record<string, { label: string; icon: IconName }> = {
  cleanup: { label: "Mover a la caché de borrado", icon: "trash" },
  organize: { label: "Mover a carpeta", icon: "move" },
  scan: { label: "Análisis de carpetas", icon: "scan" },
  restore: { label: "Restaurar desde la caché", icon: "refresh" },
  evict: { label: "Límite de la caché: a la papelera", icon: "storage" },
};
// `trashed`, `failed` and `evicted` only appear in records written by 0.3.0 and earlier.
const ITEM: Record<string, string> = {
  cached: "En la caché", trashed: "En la papelera", moved: "Movido", blocked: "Sin cambios", failed: "Error",
  restored: "Restaurado", evicted: "A la papelera", pending: "Sin confirmar", unknown: "Por revisar", done: "Completado",
};

function result(r: HistoryRecord): string {
  const is = (...states: string[]) => r.items.filter((i) => states.includes(i.status)).length;
  if (!r.done || is("pending", "unknown")) return "Interrumpido · revisa los archivos";
  const bad = is("blocked", "failed");
  if (!bad) return "Completado";
  return bad === r.items.length ? "Bloqueado · sin cambios" : `Parcial · ${count(bad)} sin aplicar`;
}

export default function History() {
  const [tab, setTab] = useState<"ops" | "cache">("ops");
  return (
    <div className="page fit">
      <PageHead title="Cada cambio, documentado." sub="Consulta las operaciones aprobadas, su resultado y lo que puedes restaurar." />
      <section className="panel grow" aria-labelledby="hist-title">
        <h2 className="sr-only" id="hist-title">Historial</h2>
        <div className="segmented" role="group" aria-label="Vista">
          <button className="btn btn-wide" aria-pressed={tab === "ops"} onClick={() => setTab("ops")}><Icon name="history" />Registro de operaciones</button>
          <button className="btn btn-wide" aria-pressed={tab === "cache"} onClick={() => setTab("cache")}><Icon name="storage" />Caché de borrado</button>
        </div>
        {tab === "ops" ? <Operations /> : <Cache />}
      </section>
    </div>
  );
}

function Operations() {
  const { version } = useApp();
  const [page, setPage] = useState(0);
  const { data, error } = useLoad(() => api.history(page), [page, version]);
  const [open, setOpen] = useState<string | null>(null);
  if (error) return <ErrorBox message={error} />;
  return (
    <>
      {data && data.unreadable > 0 && <ErrorBox message={`${count(data.unreadable)} líneas del historial están dañadas y no se pueden mostrar.`} />}
      <div className="table-wrap grow">
        <table className="table">
          <thead><tr><th>Operación</th><th>Archivos</th><th>Tamaño</th><th>Resultado</th><th>Fecha</th><th><span className="sr-only">Detalle</span></th></tr></thead>
          <tbody>
            {data?.records.map((r) => {
              const k = KIND[r.kind] ?? { label: r.kind, icon: "history" as IconName };
              const scan = r.kind === "scan";
              return (
                <Fragment key={r.id}>
                  <tr>
                    <td className="name"><span className="row"><Icon name={k.icon} />{k.label}</span></td>
                    <td className="num">{count(scan ? Number.parseInt(r.items[0]?.detail ?? "", 10) || 0 : r.items.length)}</td>
                    <td className="num">{bytes(r.items.reduce((a, i) => a + i.size, 0))}</td>
                    <td>{result(r)}</td>
                    <td className="num">{dateTime(r.at)}</td>
                    <td>{!scan && <button className="link-btn" aria-expanded={open === r.id} onClick={() => setOpen(open === r.id ? null : r.id)}>{open === r.id ? "Ocultar" : "Ver detalles"}</button>}</td>
                  </tr>
                  {open === r.id && (
                    <tr>
                      <td colSpan={6} style={{ background: "var(--background)" }}>
                        <div className="list-rows">
                          {r.items.map((i, n) => (
                            <div key={n} className="list-row" style={{ alignItems: "flex-start" }}>
                              <span className="pill" style={{ minWidth: 110, textAlign: "center" }}>{ITEM[i.status] ?? i.status}</span>
                              <div className="grow"><div className="path">{i.file}</div><div className="muted path">{i.detail}</div></div>
                              <span className="num">{bytes(i.size)}</span>
                            </div>
                          ))}
                        </div>
                      </td>
                    </tr>
                  )}
                </Fragment>
              );
            })}
          </tbody>
        </table>
        {data && !data.total && <p className="note" style={{ padding: 16 }}>Todavía no hay operaciones registradas.</p>}
      </div>
      {data && <Pager page={page} total={data.total} onPage={setPage} />}
      <p className="strong-note">Mover a la caché no libera espacio: los archivos siguen en el disco hasta que tú vacíes esa carpeta.</p>
    </>
  );
}

function Cache() {
  const { status, version, notify, fail, refresh, reveal } = useApp();
  const [page, setPage] = useState(0);
  const { data, error } = useLoad(() => api.cache(page), [page, version]);
  const [busy, setBusy] = useState<string | null>(null);
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const restore = async (id: string) => {
    setBusy(id);
    await api.restore(id).then(({ path, warning }) => {
      if (warning) fail(`Restaurado en ${path}. ${warning}`);
      else notify(`Restaurado en ${path}`);
    }, fail);
    setBusy(null);
    refresh();
  };
  const pct = data.max_bytes ? Math.min(100, (data.total_bytes / data.max_bytes) * 100) : 0;
  return (
    <>
      <WriteBlock />
      <div className="stack" style={{ gap: 8 }}>
        <div className="spread wrap">
          <span className="caps">Uso de la caché · {bytes(data.total_bytes)} de {bytes(data.max_bytes)}</span>
          <button className="btn btn-sm" onClick={() => reveal({ kind: "cache" })}><Icon name="reveal" size={16} />Abrir carpeta de la caché</button>
        </div>
        <div className="meter" role="meter" aria-label="Uso de la caché" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)}>
          <div style={{ width: `${pct}%` }} />
        </div>
      </div>
      <div className="table-wrap grow">
        <table className="table">
          <thead><tr><th>Archivo</th><th>Ubicación original</th><th>Tamaño</th><th>Retirado</th><th><span className="sr-only">Acción</span></th></tr></thead>
          <tbody>
            {data.entries.items.map((e) => (
              <tr key={e.id}>
                <td className="name"><span className="trunc" style={{ display: "block", maxWidth: 220 }} title={e.name}>{e.name}</span></td>
                <td><span className="trunc" style={{ display: "block", maxWidth: 360 }} title={e.original}>{e.original}</span></td>
                <td className="num">{bytes(e.size)}</td>
                <td className="num">{dateTime(e.deleted_at)}{e.old && <div className="muted">Hace más de {data.max_days} días</div>}</td>
                <td>
                  {e.restorable
                    ? <button className="btn btn-sm" aria-label={`Restaurar ${e.name}`} disabled={busy !== null || Boolean(status?.write_block)} onClick={() => restore(e.id)}><Icon name="refresh" size={16} />Restaurar</button>
                    : <span className="muted">No se puede restaurar desde aquí</span>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {!data.entries.total && <p className="note" style={{ padding: 16 }}>La caché está vacía. Las copias que retires aparecerán aquí y podrás restaurarlas a su ruta original.</p>}
      </div>
      <Pager page={page} total={data.entries.total} onPage={setPage} />
      {data.orphans.length > 0 && (
        <p className="note">
          <strong>{count(data.orphans.length)} {data.orphans.length === 1 ? "archivo de la carpeta no está" : "archivos de la carpeta no están"} en el índice</strong>{" "}
          ({data.orphans.slice(0, 3).map((o) => o.name).join(", ")}{data.orphans.length > 3 ? "…" : ""}). FindMyFile no los toca: abre la carpeta para decidir qué hacer.
        </p>
      )}
      <p className="note">Si la caché se llena, no se retiran más archivos. FindMyFile nunca la vacía: abre la carpeta y borra lo que ya no necesites.</p>
    </>
  );
}
