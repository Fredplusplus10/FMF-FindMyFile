// Second level of the map: the groups behind one block and the exact place of each copy.
import { useState } from "react";
import { Icon, fileIcon } from "../Icon";
import { api, type Bucket, type BucketRef, type GroupTile, type Root } from "../lib/api";
import { bytes, count, plural } from "../lib/format";
import { Treemap, TileTable, type Tile } from "../Treemap";
import { ErrorBox, PageHead, place, rootIcon, useApp, useLoad } from "../ui";
import { ListToggle } from "./Overview";

const ALL = { folder: "Todas las carpetas", type: "Todos los tipos", age: "Todas las fechas" };
const REST = "rest";

export default function Explore({ bucket, total, roots, asList, onList, onBack }: {
  bucket: BucketRef; total: Bucket; roots: Root[]; asList: boolean; onList: (v: boolean) => void; onBack: () => void;
}) {
  const { go, version } = useApp();
  const { data, error } = useLoad(() => api.explore(bucket.dim, bucket.key), [bucket.dim, bucket.key, version]);
  const [key, setKey] = useState<string | null>(null);
  const picked = data?.tiles.find((t) => String(t.group) === key) ?? (key === REST ? null : data?.tiles[0] ?? null);
  const tiles: Tile[] = (data?.tiles ?? []).map((t) => ({ key: String(t.group), label: t.name, bytes: t.bytes, copies: t.copies, icon: fileIcon(t) }));
  if (data && data.rest_groups > 0) tiles.push({ key: REST, label: "Otros archivos", bytes: data.rest_bytes, copies: data.rest_copies, icon: "files" });
  const map = { tiles, total: total.bytes, selected: picked ? String(picked.group) : REST, onSelect: setKey, label: `Grupos de ${bucket.label}` };

  return (
    <div className="page">
      <PageHead title="Explora el espacio redundante." sub="Selecciona un bloque para ver el grupo y sus ubicaciones exactas." />
      <nav className="panel crumbs" aria-label="Nivel del mapa">
        <span className="row wrap">
          <button className="link-btn plain row" autoFocus onClick={onBack}><Icon name="back" />{ALL[bucket.dim]}</button>
          <span aria-current="page">/ {bucket.label}</span>
        </span>
        <span className="num">{bytes(total.bytes)} · {plural(total.copies, "copia redundante", "copias redundantes")}</span>
      </nav>
      {error && <ErrorBox message={error} />}
      <div className="cols cols-inspector" style={{ minHeight: 460 }}>
        <section className="panel" aria-labelledby="map-title">
          <div className="spread wrap">
            <div>
              <h2 className="panel-title" id="map-title">Mapa de {bucket.label}</h2>
              <p className="note">Por grupo de archivos · área proporcional al espacio redundante</p>
            </div>
            <ListToggle asList={asList} onList={onList} />
          </div>
          {asList ? <TileTable {...map} /> : <Treemap {...map} stacked />}
        </section>
        {data && (picked ? <GroupInspector key={picked.group} tile={picked} bucket={bucket} roots={roots} /> : (
          <aside className="panel" aria-labelledby="grp-title">
            <div className="row" style={{ gap: 12 }}><Icon name="files" size={30} /><h2 className="panel-title-lg" id="grp-title">Otros archivos</h2></div>
            <p className="note">{plural(data.rest_groups, "grupo más pequeño", "grupos más pequeños")} en un solo bloque.</p>
            <div className="grow"><div className="metric num">{bytes(data.rest_bytes)}</div><div className="caps">Espacio redundante</div></div>
            <button className="btn btn-primary btn-block" onClick={() => go("duplicates", { bucket })}><Icon name="arrow" />Revisar todos los grupos</button>
          </aside>
        ))}
      </div>
    </div>
  );
}

function GroupInspector({ tile, bucket, roots }: { tile: GroupTile; bucket: BucketRef; roots: Root[] }) {
  const { go, reveal } = useApp();
  const { data: g, error } = useLoad(() => api.group(tile.group, 0), [tile.group]);
  const more = g ? g.members.total - g.members.items.length : 0;
  return (
    <aside className="panel" aria-labelledby="grp-title">
      <div>
        <div className="row" style={{ gap: 14 }}><Icon name={fileIcon(tile)} size={32} /><h2 className="panel-title-lg path" id="grp-title">{tile.name}</h2></div>
        {g && <p className="note" style={{ marginTop: 6 }}>{count(g.files)} archivos idénticos · {bytes(g.size)} por archivo</p>}
      </div>
      {error && <ErrorBox message={error} />}
      {g && (
        <>
          <div style={{ paddingBottom: 14, borderBottom: "1px solid var(--divider)" }}>
            <div className="metric num">{bytes(g.wasted)}</div>
            <div className="caps">Espacio redundante</div>
            {tile.bytes !== g.wasted && <p className="note">{bytes(tile.bytes)} en {bucket.label}</p>}
          </div>
          <div className="grow">
            <h3 className="panel-title">Ubicaciones</h3>
            <ul className="list-rows plain-list">
              {g.members.items.map((f, i) => {
                const where = place(f, roots);
                const keep = i === 0;
                return (
                  <li key={f.id} className="list-row">
                    <Icon name={keep ? "keep" : where.includes(" / ") ? "folder" : rootIcon(where)} size={20} />
                    <button className="link-btn plain grow path" style={{ fontWeight: 650 }} title={`Abrir ubicación: ${f.display}`} onClick={() => reveal({ kind: "file", id: f.id })}>
                      {where}{f.name !== tile.name && <span className="muted"> / {f.name}</span>}
                    </button>
                    <span className="muted">{keep ? "Conservar" : "Copia"}</span>
                  </li>
                );
              })}
            </ul>
            {more > 0 && <p className="note">Y {count(more)} más, en el grupo de duplicados.</p>}
          </div>
        </>
      )}
      <button className="btn btn-primary btn-block" onClick={() => go("duplicates", { bucket, group: tile.group })}><Icon name="arrow" />Revisar grupo de duplicados</button>
    </aside>
  );
}
