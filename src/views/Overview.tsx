import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Icon, CATEGORY_ICON, type IconName } from "../Icon";
import { api, type Bucket, type Overview as Data, type Root } from "../lib/api";
import { bytes, count, percent } from "../lib/format";
import { squarify } from "../lib/treemap";
import { Empty, ErrorBox, NoResults, PageHead, useApp, useLoad } from "../ui";

type Dim = "folder" | "type" | "age";
const DIMS: { id: Dim; label: string; icon: IconName }[] = [
  { id: "folder", label: "Carpeta", icon: "folder" },
  { id: "type", label: "Tipo", icon: "file-type" },
  { id: "age", label: "Antigüedad", icon: "age" },
];
const ROOT_ICON: Record<string, IconName> = {
  Descargas: "downloads", "Vídeos": "videos", "Imágenes": "images", Documentos: "documents", Escritorio: "desktop", "Música": "audio",
};

function bucketIcon(dim: Dim, b: Bucket, roots: Root[]): IconName {
  if (dim === "type") return CATEGORY_ICON[b.key] ?? "files";
  if (dim === "age") return "age";
  return ROOT_ICON[roots[Number(b.key)]?.label ?? ""] ?? "folder";
}

export default function Overview() {
  const { status, version } = useApp();
  const { data, error } = useLoad(api.overview, [version]);
  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  if (error) return <div className="page"><ErrorBox message={error} /></div>;
  if (!data) return <div className="page" aria-busy="true" />;
  return <Loaded data={data} />;
}

function Loaded({ data }: { data: Data }) {
  const { go } = useApp();
  const s = data.summary;
  const [dim, setDim] = useState<Dim>("folder");
  const [asList, setAsList] = useState(false);
  const buckets = dim === "folder" ? s.by_folder : dim === "type" ? s.by_type : s.by_age;
  const [key, setKey] = useState<string | null>(null);
  const selected = buckets.find((b) => b.key === key) ?? buckets[0] ?? null;
  const keep = Math.max(0, s.analyzed_bytes - s.recoverable_bytes);

  return (
    <div className="page">
      <PageHead title="Tu almacenamiento, en cifras." sub="Identifica las copias que ocupan espacio y revisa sus ubicaciones." />
      <section className="panel" aria-label="Cifras del análisis" style={{ display: "grid", gridTemplateColumns: "1.35fr repeat(4, 1fr)", gap: 0, padding: "16px 0" }}>
        <div style={{ padding: "0 20px" }}>
          <div className="caps">Potencialmente recuperable</div>
          <div className="big num" style={{ marginTop: 8 }}>{bytes(s.recoverable_bytes)}</div>
          <div className="muted" style={{ marginTop: 6 }}>{percent(s.recoverable_bytes, s.analyzed_bytes)} de {bytes(s.analyzed_bytes)} analizados</div>
        </div>
        <Stat icon="files" value={count(s.files)} label="Archivos analizados" />
        <Stat icon="copies" value={count(s.redundant_copies)} label="Copias redundantes" />
        <Stat icon="groups" value={count(s.groups)} label="Grupos verificados" />
        <Stat icon="similar-groups" value={count(s.similar_groups)} label="Grupos similares" />
      </section>

      <section aria-label="Espacio analizado" className="stack" style={{ gap: 8 }}>
        <div className="spread">
          <span className="caps">
            Espacio analizado · {bytes(s.analyzed_bytes)}
            {s.skipped > 0 && <span title="Enlaces, archivos del sistema, solo en la nube o sin permiso"> · {count(s.skipped)} omitidos</span>}
            {s.unverifiable > 0 && <span title="Cambiaron durante el análisis y no se cuentan"> · {count(s.unverifiable)} sin verificar</span>}
          </span>
          <strong>{bytes(s.recoverable_bytes)} potencialmente recuperables</strong>
        </div>
        <div className="bar" role="img" aria-label={`${bytes(keep)} a conservar y ${bytes(s.recoverable_bytes)} recuperables`}>
          <div className="bar-rest">{bytes(keep)} · Espacio a conservar</div>
          {s.recoverable_bytes > 0 && (
            <div className="bar-part" style={{ width: `${(s.recoverable_bytes / Math.max(1, s.analyzed_bytes)) * 100}%` }}>
              {percent(s.recoverable_bytes, s.analyzed_bytes)}
            </div>
          )}
        </div>
      </section>

      <div className="cols cols-inspector" style={{ minHeight: 400 }}>
        <section className="panel" aria-labelledby="explore-title">
          <h2 className="panel-title" id="explore-title">Explorar espacio redundante</h2>
          <div className="spread">
            <div className="segmented" role="group" aria-label="Agrupar por">
              {DIMS.map((d) => (
                <button key={d.id} className="btn" aria-pressed={dim === d.id} onClick={() => { setDim(d.id); setKey(null); }}>
                  <Icon name={d.icon} />{d.label}
                </button>
              ))}
            </div>
            <button className="btn" aria-pressed={asList} onClick={() => setAsList((v) => !v)}><Icon name="list" />Lista</button>
          </div>
          {!buckets.length ? (
            <Empty icon="check" title="No hay copias exactas" text="No se encontraron archivos con contenido idéntico en las carpetas analizadas." />
          ) : asList ? (
            <BucketTable buckets={buckets} total={s.recoverable_bytes} selected={selected?.key ?? null} onSelect={setKey} />
          ) : (
            <Treemap buckets={buckets} total={s.recoverable_bytes} selected={selected?.key ?? null} onSelect={setKey} iconOf={(b) => bucketIcon(dim, b, data.roots)} />
          )}
        </section>
        {selected ? (
          <Inspector dim={dim} bucket={selected} total={s.recoverable_bytes} roots={data.roots} icon={bucketIcon(dim, selected, data.roots)}
            onReview={() => go("duplicates", dim === "folder" ? { root: Number(selected.key) } : {})} />
        ) : (
          <Recommendations items={data.recommendations} />
        )}
      </div>
      {selected && data.recommendations.length > 0 && <Recommendations items={data.recommendations} />}
    </div>
  );
}

function Stat({ icon, value, label }: { icon: IconName; value: string; label: string }) {
  return (
    <div style={{ borderLeft: "1px solid var(--divider)", padding: "10px 16px", display: "flex", flexDirection: "column", gap: 10 }}>
      <div className="row" style={{ gap: 14 }}><Icon name={icon} size={30} /><span className="metric num">{value}</span></div>
      <span className="muted">{label}</span>
    </div>
  );
}

function Treemap({ buckets, total, selected, onSelect, iconOf }: {
  buckets: Bucket[]; total: number; selected: string | null; onSelect: (k: string) => void; iconOf: (b: Bucket) => IconName;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => e && setSize({ w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const cells = squarify(buckets, (b) => b.bytes, size.w, size.h);
  let tone = 0;
  return (
    <div ref={box} className="treemap" role="group" aria-label="Mapa proporcional al espacio redundante">
      {cells.map(({ item: b, x, y, w, h }) => {
        const on = b.key === selected;
        const t = on ? 0 : Math.min(4, ++tone);
        const tiny = w < 46 || h < 30;
        return (
          <button key={b.key} className={`cell${w < 130 || h < 80 ? " small" : ""}`} data-tone={t} aria-pressed={on}
            aria-label={`${b.label}: ${bytes(b.bytes)}, ${percent(b.bytes, total)}`} title={`${b.label} · ${bytes(b.bytes)}`}
            onClick={() => onSelect(b.key)}
            style={{ left: x + 2, top: y + 2, width: Math.max(0, w - 4), height: Math.max(0, h - 4) }}>
            {!tiny && <span className="cell-name"><Icon name={iconOf(b)} size={20} /><span className="trunc">{b.label}</span></span>}
            {!tiny && <span className="cell-size num">{bytes(b.bytes)}</span>}
            {!tiny && <span className="cell-pct num">{percent(b.bytes, total)}</span>}
          </button>
        );
      })}
    </div>
  );
}

function BucketTable({ buckets, total, selected, onSelect }: { buckets: Bucket[]; total: number; selected: string | null; onSelect: (k: string) => void }) {
  return (
    <div className="table-wrap">
      <table className="table">
        <thead><tr><th>Grupo</th><th>Redundante</th><th>Copias</th><th>Del total</th></tr></thead>
        <tbody>
          {buckets.map((b) => (
            <tr key={b.key} className="clickable" aria-selected={b.key === selected} onClick={() => onSelect(b.key)}>
              <td className="name"><button className="link-btn" style={{ textDecoration: "none" }} onClick={() => onSelect(b.key)}>{b.label}</button></td>
              <td className="num">{bytes(b.bytes)}</td>
              <td className="num">{count(b.copies)}</td>
              <td className="num">{percent(b.bytes, total)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function Inspector({ dim, bucket, total, roots, icon, onReview }: {
  dim: Dim; bucket: Bucket; total: number; roots: Root[]; icon: IconName; onReview: () => void;
}) {
  const [top, setTop] = useState<{ name: string; size: number; category: string }[] | null>(null);
  useEffect(() => {
    let live = true;
    setTop(null);
    api.redundant(dim, bucket.key).then((list) => { if (live) setTop(list.map((r) => ({ name: r.file.name, size: r.file.size, category: r.file.category }))); }, () => live && setTop([]));
    return () => { live = false; };
  }, [dim, bucket.key]);
  const shown = top?.slice(0, 5) ?? [];
  const rest = bucket.bytes - shown.reduce((a, f) => a + f.size, 0);
  const where = dim === "folder" ? roots[Number(bucket.key)]?.display : dim === "type" ? "Agrupado por tipo de archivo" : "Agrupado por fecha de modificación";

  return (
    <aside className="panel" aria-labelledby="insp-title">
      <div>
        <div className="row" style={{ gap: 12 }}><Icon name={icon} size={30} /><h2 className="panel-title-lg" id="insp-title">{bucket.label}</h2></div>
        <p className="note path" style={{ marginTop: 4, paddingBottom: 10, borderBottom: "1px solid var(--divider)" }}>{where}</p>
      </div>
      <div style={{ display: "grid", gridTemplateColumns: "repeat(3, 1fr)" }}>
        <div><div className="metric num">{bytes(bucket.bytes)}</div><div className="caps" style={{ textTransform: "none" }}>Redundantes</div></div>
        <div><div className="metric num">{count(bucket.copies)}</div><div className="caps" style={{ textTransform: "none" }}>Copias</div></div>
        <div><div className="metric num">{percent(bucket.bytes, total)}</div><div className="caps" style={{ textTransform: "none" }}>Del total</div></div>
      </div>
      <div className="grow">
        <div className="spread"><strong style={{ fontSize: 16 }}>Principales archivos</strong><span className="caps">Redundante</span></div>
        <div className="list-rows">
          {top === null && <p className="note">Cargando…</p>}
          {shown.map((f, i) => (
            <div key={i} className="list-row" style={{ padding: "6px 0" }}>
              <Icon name={CATEGORY_ICON[f.category] ?? "files"} size={18} />
              <span className="grow trunc">{f.name}</span>
              <strong className="num">{bytes(f.size)}</strong>
            </div>
          ))}
          {top !== null && rest > 0 && top.length > 5 && (
            <div className="list-row" style={{ padding: "6px 0" }}>
              <Icon name="files" size={18} /><span className="grow">Otros archivos</span><strong className="num">{bytes(rest)}</strong>
            </div>
          )}
        </div>
      </div>
      <button className="btn btn-primary btn-block" onClick={onReview}>
        <Icon name="arrow" />{dim === "folder" ? `Revisar duplicados en ${bucket.label}` : "Revisar duplicados"}
      </button>
    </aside>
  );
}

function Recommendations({ items }: { items: Data["recommendations"] }) {
  return (
    <section className="panel" aria-labelledby="rec-title">
      <h2 className="panel-title" id="rec-title">Recomendaciones</h2>
      {!items.length && <p className="note">Tus carpetas ya están en orden: no hay sugerencias por ahora.</p>}
      <div className="list-rows">
        {items.map((r) => (
          <div key={r.title} className="list-row" style={{ alignItems: "flex-start" }}>
            <Icon name="arrow" />
            <div><strong>{r.title}</strong><p className="note" style={{ marginTop: 2 }}>{r.detail}</p></div>
          </div>
        ))}
      </div>
    </section>
  );
}
