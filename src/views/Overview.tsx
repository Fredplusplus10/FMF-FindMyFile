import { useState } from "react";
import { Icon, CATEGORY_ICON, fileIcon, type IconName } from "../Icon";
import { api, type Bucket, type BucketRef, type Dim, type Overview as Data, type Root } from "../lib/api";
import { bytes, count, percent, plural } from "../lib/format";
import { Treemap, TileTable } from "../Treemap";
import { Empty, ErrorBox, NoResults, PageHead, Pager, rootIcon, useApp, useLoad } from "../ui";
import Explore from "./Explore";

const DIMS: { id: Dim; label: string; icon: IconName }[] = [
  { id: "folder", label: "Carpeta", icon: "folder" },
  { id: "type", label: "Tipo", icon: "file-type" },
  { id: "age", label: "Antigüedad", icon: "age" },
];

function bucketIcon(dim: Dim, key: string, roots: Root[]): IconName {
  if (dim === "type") return CATEGORY_ICON[key] ?? "files";
  return dim === "age" ? "age" : rootIcon(roots[Number(key)]?.label);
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
  const s = data.summary;
  const [dim, setDim] = useState<Dim>("folder");
  const [asList, setAsList] = useState(false);
  const [key, setKey] = useState<string | null>(null);
  const [inside, setInside] = useState(false);
  const buckets: Bucket[] = dim === "folder" ? s.by_folder : dim === "type" ? s.by_type : s.by_age;
  const selected = buckets.find((b) => b.key === key) ?? buckets[0] ?? null;

  if (inside && selected) {
    return (
      <Explore bucket={{ dim, key: selected.key, label: selected.label }} total={selected} roots={data.roots}
        asList={asList} onList={setAsList} onBack={() => { setKey(selected.key); setInside(false); }} />
    );
  }
  const tiles = buckets.map((b) => ({ ...b, icon: bucketIcon(dim, b.key, data.roots) }));
  const map = { tiles, total: s.recoverable_bytes, selected: selected?.key ?? null, onSelect: setKey, label: "Espacio redundante" };

  return (
    <div className="page">
      <PageHead title="Tu almacenamiento, en cifras." sub="Identifica las copias que ocupan espacio y revisa sus ubicaciones." />
      <section className="panel stats" aria-label="Cifras del análisis">
        <div>
          <div className="caps">Potencialmente recuperable</div>
          <div className="big num" style={{ marginTop: 8 }}>{bytes(s.recoverable_bytes)}</div>
          <div className="muted" style={{ marginTop: 6 }}>{percent(s.recoverable_bytes, s.analyzed_bytes)} de {bytes(s.analyzed_bytes)} analizados</div>
        </div>
        <Stat icon="files" value={count(s.files)} label="Archivos analizados" />
        <Stat icon="copies" value={count(s.redundant_copies)} label="Copias redundantes" />
        <Stat icon="groups" value={count(s.groups)} label="Grupos verificados" />
        <Stat icon="similar-groups" value={count(s.similar_groups)} label="Grupos similares" />
      </section>
      <SpaceBar analyzed={s.analyzed_bytes} redundant={s.recoverable_bytes} unverifiable={s.unverifiable} skipped={s.skipped} />

      <div className="cols cols-inspector" style={{ minHeight: 400 }}>
        <section className="panel" aria-labelledby="explore-title">
          <h2 className="panel-title" id="explore-title">Explorar espacio redundante</h2>
          <div className="spread wrap">
            <div className="segmented" role="group" aria-label="Agrupar por">
              {DIMS.map((d) => (
                <button key={d.id} className="btn" aria-pressed={dim === d.id} onClick={() => { setDim(d.id); setKey(null); }}>
                  <Icon name={d.icon} />{d.label}
                </button>
              ))}
            </div>
            <ListToggle asList={asList} onList={setAsList} />
          </div>
          {!buckets.length ? (
            <Empty icon="check" title="No hay copias exactas" text="No se encontraron archivos con contenido idéntico en las carpetas analizadas." />
          ) : asList ? <TileTable {...map} /> : <Treemap {...map} />}
        </section>
        {selected ? (
          <Inspector bucket={{ dim, key: selected.key, label: selected.label }} total={selected} of={s.recoverable_bytes}
            where={dim === "folder" ? data.roots[Number(selected.key)]?.display ?? "" : dim === "type" ? "Agrupado por tipo de archivo" : "Agrupado por fecha de modificación"}
            icon={bucketIcon(dim, selected.key, data.roots)} onExplore={() => setInside(true)} />
        ) : (
          <Recommendations items={data.recommendations} />
        )}
      </div>
      {selected && data.recommendations.length > 0 && <Recommendations items={data.recommendations} />}
    </div>
  );
}

export function ListToggle({ asList, onList }: { asList: boolean; onList: (v: boolean) => void }) {
  return <button className="btn" onClick={() => onList(!asList)}><Icon name={asList ? "grid" : "list"} />{asList ? "Mapa" : "Lista"}</button>;
}

function Stat({ icon, value, label }: { icon: IconName; value: string; label: string }) {
  return (
    <div className="stat">
      <div className="row" style={{ gap: 14 }}><Icon name={icon} size={30} /><span className="metric num">{value}</span></div>
      <span className="muted">{label}</span>
    </div>
  );
}

function SpaceBar({ analyzed, redundant, skipped, unverifiable }: { analyzed: number; redundant: number; skipped: number; unverifiable: number }) {
  const [open, setOpen] = useState(false);
  const keep = Math.max(0, analyzed - redundant);
  const share = (redundant / Math.max(1, analyzed)) * 100;
  return (
    <section aria-label="Espacio analizado" className="stack" style={{ gap: 8 }}>
      <div className="spread wrap">
        <span className="caps">Espacio analizado · {bytes(analyzed)}{unverifiable > 0 && ` · ${count(unverifiable)} sin verificar`}</span>
        <strong>{bytes(redundant)} potencialmente recuperables</strong>
      </div>
      <div className="bar" role="img" aria-label={`${bytes(keep)} a conservar y ${bytes(redundant)} recuperables`}>
        <div className="bar-rest"><span>{bytes(keep)} · Espacio a conservar</span></div>
        {/* Width is the exact share; the figure only goes inside when it fits. */}
        {redundant > 0 && <div className="bar-part" style={{ width: `${share}%` }}>{share >= 8 && <span>{percent(redundant, analyzed)}</span>}</div>}
      </div>
      {skipped > 0 && (
        <div>
          <button className="link-btn row" aria-expanded={open} onClick={() => setOpen(!open)}>
            <Icon name="help" size={16} />{plural(skipped, "elemento omitido", "elementos omitidos")}: {open ? "ocultar" : "ver cuáles y por qué"}
          </button>
          {open && <SkippedList />}
        </div>
      )}
    </section>
  );
}

const SKIPPED: Record<string, string> = {
  link: "Enlace o punto de unión: no se sigue", special: "No es un archivo normal", cloud_placeholder: "Solo está en la nube",
  system: "Carpeta o archivo del sistema", managed: "Lo gestiona otra herramienta", other_volume: "Está en otra unidad",
  unreadable: "No se pudo leer",
};

function SkippedList() {
  const [page, setPage] = useState(0);
  const { data, error } = useLoad(() => api.skipped(page), [page]);
  if (error) return <ErrorBox message={error} />;
  if (!data) return null;
  return (
    <section className="panel" aria-label="Elementos omitidos" style={{ marginTop: 10 }}>
      <div className="table-wrap" style={{ maxHeight: 320 }} tabIndex={0}>
        <table className="table">
          <thead><tr><th>Elemento</th><th>Motivo</th></tr></thead>
          <tbody>
            {data.items.map((s, i) => (
              <tr key={i}><td className="path">{s.display}</td><td>{SKIPPED[s.reason.kind] ?? s.reason.kind}{s.reason.detail && <div className="muted">{s.reason.detail}</div>}</td></tr>
            ))}
          </tbody>
        </table>
        {!data.items.length && <p className="note">Solo se guarda el detalle de los primeros 2000.</p>}
      </div>
      <Pager page={page} total={data.total} onPage={setPage} />
    </section>
  );
}

function Inspector({ bucket, total, of, where, icon, onExplore }: {
  bucket: BucketRef; total: Bucket; of: number; where: string; icon: IconName; onExplore: () => void;
}) {
  const { go, version } = useApp();
  const { data } = useLoad(() => api.explore(bucket.dim, bucket.key), [bucket.dim, bucket.key, version]);
  const top = data?.tiles.slice(0, 5) ?? [];
  const rest = total.bytes - top.reduce((a, t) => a + t.bytes, 0);
  return (
    <aside className="panel" aria-labelledby="insp-title">
      <div>
        <div className="row" style={{ gap: 12 }}><Icon name={icon} size={30} /><h2 className="panel-title-lg" id="insp-title">{bucket.label}</h2></div>
        <p className="note path" style={{ marginTop: 4, paddingBottom: 10, borderBottom: "1px solid var(--divider)" }}>{where}</p>
      </div>
      <div className="thirds">
        <div><div className="metric num">{bytes(total.bytes)}</div><div className="muted">Redundantes</div></div>
        <div><div className="metric num">{count(total.copies)}</div><div className="muted">Copias</div></div>
        <div><div className="metric num">{percent(total.bytes, of)}</div><div className="muted">Del total</div></div>
      </div>
      <div className="grow">
        <div className="spread"><strong style={{ fontSize: 16 }}>Principales archivos</strong><span className="caps">Redundante</span></div>
        <div className="list-rows">
          {!data && <p className="note">Cargando…</p>}
          {top.map((t) => (
            <button key={t.group} className="list-row tight as-row" title={`Ver el grupo de ${t.name}`} onClick={() => go("duplicates", { bucket, group: t.group })}>
              <Icon name={fileIcon(t)} /><span className="grow trunc">{t.name}</span><strong className="num">{bytes(t.bytes)}</strong>
            </button>
          ))}
          {data && rest > 0 && <div className="list-row tight"><Icon name="files" /><span className="grow">Otros archivos</span><strong className="num">{bytes(rest)}</strong></div>}
        </div>
      </div>
      <button className="btn btn-block" onClick={onExplore}><Icon name="grid" />Ver mapa por grupos</button>
      <button className="btn btn-primary btn-block" onClick={() => go("duplicates", { bucket })}><Icon name="arrow" />Revisar duplicados: {bucket.label}</button>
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
