import { useEffect, useState } from "react";
import { Icon, fileIcon } from "../Icon";
import { api, type BucketRef, type Dim, type GroupRow } from "../lib/api";
import { bytes, count } from "../lib/format";
import { EMPTY, dropGroup, isLast, selectOnly, toggle, type Selection } from "../lib/selection";
import { ErrorBox, KEEP_REASON, NoResults, PageHead, Pager, place, useApp, useLoad } from "../ui";

export default function Duplicates() {
  const { status, version, nav, review, fail } = useApp();
  const [bucket, setBucket] = useState<BucketRef | null>(nav.bucket ?? null);
  // `focus` asks for the page that holds a group; paging by hand drops it.
  const [at, setAt] = useState<{ page: number; focus: number | null }>({ page: 0, focus: nav.group ?? null });
  const [current, setCurrent] = useState<number | null>(nav.group ?? null);
  // Selection is explicit and empty by default: nothing is ever pre-selected for removal.
  const [chosen, setChosen] = useState<Selection>(EMPTY);
  const [busy, setBusy] = useState(false);
  const ready = Boolean(status?.has_results);
  const overview = useLoad(() => (ready ? api.overview() : Promise.resolve(null)), [version, ready]).data;
  const { data, error, reload } = useLoad(() => (ready ? api.groups(bucket, at.page, at.focus) : Promise.resolve(null)), [bucket?.dim, bucket?.key, at, version, ready]);

  useEffect(() => { setChosen(EMPTY); }, [version]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const group = data?.items.find((g) => g.id === current) ?? data?.items[0] ?? null;
  const selectedBytes = [...chosen.values()].reduce((a, v) => a + v.size, 0);

  const submit = async () => {
    setBusy(true);
    await api.cleanupPlan([...chosen.keys()]).then((plan) => review(plan, "duplicates"), fail);
    setBusy(false);
  };

  const filters: [string, Dim, { key: string; label: string }[]][] = overview
    ? [["Carpeta", "folder", overview.summary.by_folder], ["Tipo", "type", overview.summary.by_type], ["Antigüedad", "age", overview.summary.by_age]]
    : [];
  const filterBy = (value: string) => {
    const dim = value.slice(0, value.indexOf(":")) as Dim;
    const key = value.slice(value.indexOf(":") + 1);
    const label = filters.find(([, d]) => d === dim)?.[2].find((b) => b.key === key)?.label;
    setBucket(label === undefined ? null : { dim, key, label });
    setAt({ page: 0, focus: null });
  };

  return (
    <div className="page fit">
      <PageHead title="Revisa las copias verificadas." sub={overview
        ? `${count(overview.summary.groups)} grupos · ${count(overview.summary.redundant_copies)} copias redundantes · ${bytes(overview.summary.recoverable_bytes)} de espacio potencial.`
        : "Tú eliges qué copias retirar."} />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-sidebar">
        <section className="panel" aria-labelledby="groups-title">
          <h2 className="panel-title" id="groups-title">Grupos de duplicados</h2>
          <div className="row">
            <Icon name="filter" size={20} />
            <label className="sr-only" htmlFor="filter">Mostrar grupos con copias en</label>
            <select id="filter" className="select grow" value={bucket ? `${bucket.dim}:${bucket.key}` : ""} onChange={(e) => filterBy(e.target.value)}>
              <option value="">Todas las carpetas</option>
              {filters.map(([name, dim, list]) => (
                <optgroup key={dim} label={name}>{list.map((b) => <option key={b.key} value={`${dim}:${b.key}`}>{b.label}</option>)}</optgroup>
              ))}
            </select>
          </div>
          <div className="stack table-wrap grow" style={{ gap: 8, paddingRight: 4 }}>
            {data?.items.map((g) => (
              <button key={g.id} className="option" aria-current={g.id === group?.id} onClick={() => setCurrent(g.id)}>
                <Icon name={fileIcon(g.keep)} size={26} />
                <span className="grow">
                  <span className="option-title trunc" style={{ display: "block" }}>{g.keep.name}</span>
                  <span className="option-sub">{count(g.files)} archivos · {count(g.files - 1)} {g.files === 2 ? "copia" : "copias"}</span>
                </span>
                <strong className="num" style={{ fontSize: 16 }}>{bytes(g.wasted)}</strong>
              </button>
            ))}
            {data && !data.items.length && <p className="note">No hay grupos con este filtro.</p>}
          </div>
          {data && <Pager page={data.page} total={data.total} onPage={(page) => { setAt({ page, focus: null }); setCurrent(null); }} />}
        </section>
        <section className="panel" aria-labelledby="group-title">
          {group ? <Members key={group.id} group={group} chosen={chosen} setChosen={setChosen} onKeeper={reload} /> : <p className="note">Selecciona un grupo para comparar sus copias.</p>}
        </section>
      </div>
      <section className="panel actions">
        <strong className="grow" style={{ fontSize: 17 }} aria-live="polite">
          {count(chosen.size)} {chosen.size === 1 ? "archivo seleccionado" : "archivos seleccionados"} · {bytes(selectedBytes)} potenciales
        </strong>
        {chosen.size > 0 && <button className="btn" onClick={() => setChosen(EMPTY)}>Quitar selección</button>}
        <button className="btn btn-primary btn-wide" disabled={!chosen.size || busy} onClick={submit}><Icon name="arrow" />Revisar selección</button>
      </section>
    </div>
  );
}

function Members({ group, chosen, setChosen, onKeeper }: {
  group: GroupRow; chosen: Selection; setChosen: (next: (s: Selection) => Selection) => void; onKeeper: () => void;
}) {
  const { status, version, fail, notify } = useApp();
  const [page, setPage] = useState(0);
  const { data, error, reload } = useLoad(() => api.group(group.id, page), [group.id, page, version]);
  const roots = status?.roots ?? [];

  const suggest = () => api.suggested(group.id).then((ids) => {
    if (ids.length) setChosen((s) => selectOnly(s, group, ids));
    else notify("Este grupo no tiene copias que se puedan retirar.");
  }, fail);
  const keep = (file: number) => api.chooseKeeper(group.id, file).then(() => {
    setChosen((s) => dropGroup(s, group.id));
    setPage(0);
    reload();
    onKeeper();
  }, fail);

  return (
    <>
      <div className="spread wrap">
        <div>
          <div className="row" style={{ gap: 12 }}>
            <Icon name="duplicates" size={30} />
            <h2 className="panel-title-lg path" id="group-title">{group.keep.name}</h2>
          </div>
          <div className="row" style={{ marginTop: 6 }}><Icon name="check" />Contenido idéntico verificado · {bytes(group.size)} por archivo</div>
        </div>
        <button className="btn btn-sm" onClick={suggest}>Seleccionar copias sugeridas</button>
      </div>
      {error && <ErrorBox message={error} />}
      <div className="stack grow table-wrap" style={{ paddingRight: 4 }}>
        {data?.members.items.map((f) => {
          const isKeep = f.id === data.keep.id;
          const on = chosen.has(f.id);
          const last = isLast(chosen, group, f.id);
          const linked = f.links > 1;
          return (
            <div key={f.id} className={`member${isKeep ? " keep" : ""}`}>
              <Icon name={isKeep ? "keep" : fileIcon(f)} size={24} />
              <div className="grow">
                <div className="path" style={{ fontWeight: 650 }}>{f.display}</div>
                <div className="muted" style={{ fontSize: 13 }}>
                  {isKeep ? KEEP_REASON[data.reason] : `${place(f, roots)} · copia redundante`}
                  {linked && " · tiene enlaces físicos: retirarlo no libera espacio"}
                </div>
                <div className="row"><strong className="num">{bytes(f.size)}</strong>
                  {!isKeep && <button className="link-btn" aria-label={`Conservar ${f.display} en lugar de la sugerida`} onClick={() => keep(f.id)}>Conservar esta copia</button>}</div>
              </div>
              <button className="btn" aria-pressed={on} aria-label={`Retirar ${f.display}`} disabled={last || linked} onClick={() => setChosen((s) => toggle(s, group, f.id))}
                title={last ? "Se conserva al menos una copia de cada grupo" : undefined}>
                <Icon name={on ? "select" : isKeep || last ? "keep" : "minus"} />
                {on ? "Seleccionada" : isKeep || last ? "Conservar" : "Sin seleccionar"}
              </button>
            </div>
          );
        })}
      </div>
      {data && <Pager page={page} total={data.members.total} onPage={setPage} />}
      <p className="note">Se conserva al menos una copia independiente de este grupo.</p>
    </>
  );
}
