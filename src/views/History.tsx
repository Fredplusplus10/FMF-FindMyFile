import { useState } from "react";
import { Icon, type IconName } from "../Icon";
import { api, errorText, type HistoryRecord } from "../lib/api";
import { bytes, count, dateTime } from "../lib/format";
import { ErrorBox, PageHead, useApp, useLoad } from "../ui";

const KIND: Record<string, { label: string; icon: IconName }> = {
  cleanup: { label: "Mover a la caché de borrado", icon: "trash" },
  organize: { label: "Mover a carpeta", icon: "move" },
  scan: { label: "Análisis de carpetas", icon: "scan" },
  restore: { label: "Restaurar desde la caché", icon: "refresh" },
  evict: { label: "Límite de la caché: a la papelera", icon: "storage" },
};
const ITEM: Record<string, string> = {
  cached: "En la caché", trashed: "En la papelera", moved: "Movido", blocked: "Bloqueado", failed: "Error",
  restored: "Restaurado", evicted: "A la papelera", pending: "Sin confirmar", done: "Completado",
};

function result(r: HistoryRecord): string {
  if (!r.done) return "Interrumpido · revisa los archivos";
  const bad = r.items.filter((i) => i.status === "blocked" || i.status === "failed").length;
  if (r.kind === "scan") return "Completado";
  if (!bad) return r.kind === "cleanup" ? "Completado · restaurable" : "Completado";
  return bad === r.items.length ? "Bloqueado · sin cambios" : `Parcial · ${count(bad)} sin aplicar`;
}

export default function History({ onChange }: { onChange: () => void }) {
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
        {tab === "ops" ? <Operations /> : <Cache onChange={onChange} />}
      </section>
    </div>
  );
}

function Operations() {
  const { version } = useApp();
  const { data, error } = useLoad(api.history, [version]);
  const [open, setOpen] = useState<string | null>(null);
  if (error) return <ErrorBox message={error} />;
  return (
    <>
      <div className="table-wrap grow">
        <table className="table">
          <thead><tr><th>Operación</th><th>Archivos</th><th>Tamaño</th><th>Resultado</th><th>Fecha</th><th><span className="sr-only">Detalle</span></th></tr></thead>
          <tbody>
            {data?.map((r) => {
              const k = KIND[r.kind] ?? { label: r.kind, icon: "history" as IconName };
              const files = r.kind === "scan" ? Number(r.items[0]?.detail.split(" ")[0]?.replace(/\./g, "")) || 0 : r.items.length;
              const size = r.items.reduce((a, i) => a + i.size, 0);
              return [
                <tr key={r.id}>
                  <td className="name"><span className="row"><Icon name={k.icon} />{k.label}</span></td>
                  <td className="num">{count(files)}</td>
                  <td className="num">{bytes(size)}</td>
                  <td>{result(r)}</td>
                  <td className="num">{dateTime(r.at)}</td>
                  <td>{r.kind !== "scan" && <button className="link-btn" aria-expanded={open === r.id} onClick={() => setOpen(open === r.id ? null : r.id)}>{open === r.id ? "Ocultar" : "Ver detalles"}</button>}</td>
                </tr>,
                open === r.id && (
                  <tr key={`${r.id}-d`}>
                    <td colSpan={6} style={{ background: "var(--background)" }}>
                      <div className="list-rows">
                        {r.items.map((i, n) => (
                          <div key={n} className="list-row" style={{ alignItems: "flex-start" }}>
                            <span className="pill" style={{ minWidth: 110, textAlign: "center" }}>{ITEM[i.status] ?? i.status}</span>
                            <div className="grow"><div className="path">{i.file}</div><div className="muted">{i.detail}</div></div>
                            <span className="num">{bytes(i.size)}</span>
                          </div>
                        ))}
                      </div>
                    </td>
                  </tr>
                ),
              ];
            })}
          </tbody>
        </table>
        {data && !data.length && <p className="note" style={{ padding: 16 }}>Todavía no hay operaciones registradas.</p>}
      </div>
      <p className="strong-note">Mover a la caché no libera espacio todavía: se libera cuando el archivo sale de la caché y vacías la papelera del sistema.</p>
    </>
  );
}

function Cache({ onChange }: { onChange: () => void }) {
  const { notify } = useApp();
  const { data, error, reload } = useLoad(api.cache, []);
  const [busy, setBusy] = useState<string | null>(null);
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  const restore = async (id: string) => {
    setBusy(id);
    try {
      const path = await api.restore(id);
      notify(`Restaurado en ${path}`);
      reload();
      onChange();
    } catch (e) {
      notify(errorText(e));
    } finally {
      setBusy(null);
    }
  };
  const pct = data.max_bytes ? Math.min(100, (data.total_bytes / data.max_bytes) * 100) : 0;
  return (
    <>
      <div className="stack" style={{ gap: 8 }}>
        <div className="spread">
          <span className="caps">Uso de la caché · {bytes(data.total_bytes)} de {bytes(data.max_bytes)}</span>
          <span className="muted">Cada archivo se guarda {data.max_days} días como máximo</span>
        </div>
        <div className="meter" role="meter" aria-label="Uso de la caché" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(pct)}>
          <div style={{ width: `${pct}%` }} />
        </div>
      </div>
      <div className="table-wrap grow">
        <table className="table">
          <thead><tr><th>Archivo</th><th>Ubicación original</th><th>Tamaño</th><th>Retirado</th><th>Sale de la caché</th><th><span className="sr-only">Acción</span></th></tr></thead>
          <tbody>
            {data.entries.map((e) => (
              <tr key={e.id}>
                <td className="name"><span className="trunc" style={{ display: "block", maxWidth: 220 }}>{e.name}</span></td>
                <td><span className="trunc" style={{ display: "block", maxWidth: 360 }} title={e.original}>{e.original}</span></td>
                <td className="num">{bytes(e.size)}</td>
                <td className="num">{dateTime(e.deleted_at)}</td>
                <td className="num">{dateTime(e.expires_at)}</td>
                <td><button className="btn btn-sm" disabled={busy !== null} onClick={() => restore(e.id)}><Icon name="refresh" size={16} />Restaurar</button></td>
              </tr>
            ))}
          </tbody>
        </table>
        {!data.entries.length && <p className="note" style={{ padding: 16 }}>La caché está vacía. Las copias que retires aparecerán aquí y podrás restaurarlas a su ruta original.</p>}
      </div>
      <p className="note">Al superar el tamaño o la antigüedad máxima, los archivos más antiguos pasan a la papelera del sistema. Nunca se borran de forma permanente.</p>
    </>
  );
}
