import { useEffect, useState } from "react";
import { Icon, CATEGORY_ICON } from "../Icon";
import { api, errorText, type GroupView, type Page } from "../lib/api";
import { bytes, count } from "../lib/format";
import { ErrorBox, KEEP_REASON, NoResults, PageHead, place, useApp } from "../ui";

export default function Duplicates() {
  const { status, version, nav, review, notify } = useApp();
  const [root, setRoot] = useState<number | null>(nav.root ?? null);
  const [page, setPage] = useState(0);
  const [focus, setFocus] = useState<number | null>(nav.group ?? null);
  const [data, setData] = useState<Page<GroupView> | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [current, setCurrent] = useState<number | null>(nav.group ?? null);
  // Selection is explicit and empty by default: nothing is ever pre-selected for removal.
  const [chosen, setChosen] = useState<Map<number, number>>(new Map());
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!status?.has_results) return;
    let live = true;
    api.groups(root, page, focus).then((d) => {
      if (!live) return;
      setData(d);
      setError(null);
      if (d.page !== page) setPage(d.page);
      setFocus(null);
      setCurrent((c) => (c !== null && d.items.some((g) => g.id === c) ? c : d.items[0]?.id ?? null));
    }, (e: unknown) => live && setError(errorText(e)));
    return () => { live = false; };
    // `focus` is consumed once; re-running for it is not needed.
  }, [root, page, version, status?.has_results]);

  useEffect(() => { setChosen(new Map()); }, [version]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const roots = status.roots;
  const group = data?.items.find((g) => g.id === current) ?? null;
  const pages = data ? Math.max(1, Math.ceil(data.total / data.page_size)) : 1;
  const selectedBytes = [...chosen.values()].reduce((a, b) => a + b, 0);

  const toggle = (id: number, size: number) => setChosen((m) => {
    const next = new Map(m);
    if (next.has(id)) next.delete(id); else next.set(id, size);
    return next;
  });
  const selectSuggested = (g: GroupView) => setChosen((m) => {
    const next = new Map(m);
    for (const f of g.members) if (f.id !== g.keep && f.links <= 1) next.set(f.id, f.size);
    return next;
  });

  const submit = async () => {
    setBusy(true);
    try {
      review(await api.cleanupPlan([...chosen.keys()]), "duplicates");
    } catch (e) {
      notify(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page fit">
      <PageHead title="Revisa las copias verificadas." sub={`${count(data?.total ?? 0)} grupos con contenido idéntico. Tú eliges qué copias retirar.`} />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-sidebar">
        <section className="panel" aria-labelledby="groups-title" style={{ minHeight: 0 }}>
          <h2 className="panel-title" id="groups-title">Grupos de duplicados</h2>
          <label className="sr-only" htmlFor="root-filter">Carpeta</label>
          <select id="root-filter" className="select" value={root ?? ""} onChange={(e) => { setRoot(e.target.value === "" ? null : Number(e.target.value)); setPage(0); }}>
            <option value="">Todas las carpetas</option>
            {roots.map((r, i) => <option key={i} value={i}>{r.label}</option>)}
          </select>
          <div className="stack table-wrap grow" style={{ gap: 8, paddingRight: 4 }}>
            {data?.items.map((g) => {
              const keep = g.members.find((m) => m.id === g.keep) ?? g.members[0]!;
              return (
                <button key={g.id} className="option" aria-current={g.id === current} onClick={() => setCurrent(g.id)}>
                  <Icon name={CATEGORY_ICON[keep.category] ?? "files"} size={26} />
                  <span className="grow">
                    <span className="option-title trunc" style={{ display: "block" }}>{keep.name}</span>
                    <span className="option-sub">{g.members.length} archivos · {g.members.length - 1} {g.members.length === 2 ? "copia" : "copias"}</span>
                  </span>
                  <strong className="num" style={{ fontSize: 16 }}>{bytes(g.wasted)}</strong>
                </button>
              );
            })}
            {data && !data.items.length && <p className="note">No hay grupos en esta carpeta.</p>}
          </div>
          {pages > 1 && (
            <div className="spread">
              <button className="btn btn-sm" disabled={page === 0} onClick={() => setPage((p) => p - 1)}><Icon name="back" size={16} />Anterior</button>
              <span className="muted num">{page + 1} / {pages}</span>
              <button className="btn btn-sm" disabled={page + 1 >= pages} onClick={() => setPage((p) => p + 1)}>Siguiente<Icon name="arrow" size={16} /></button>
            </div>
          )}
        </section>

        <section className="panel" aria-labelledby="group-title">
          {!group ? <p className="note">Selecciona un grupo para comparar sus copias.</p> : (
            <>
              <div className="spread">
                <div>
                  <div className="row" style={{ gap: 12 }}>
                    <Icon name="duplicates" size={30} />
                    <h2 className="panel-title-lg path" id="group-title">{group.members.find((m) => m.id === group.keep)?.name}</h2>
                  </div>
                  <div className="row" style={{ marginTop: 6 }}><Icon name="check" />Contenido idéntico verificado · {bytes(group.size)} por archivo</div>
                </div>
                <button className="btn btn-sm" onClick={() => selectSuggested(group)}>Seleccionar copias sugeridas</button>
              </div>
              <div className="stack grow">
                {group.members.map((f) => {
                  const isKeep = f.id === group.keep;
                  const on = chosen.has(f.id);
                  const othersLeft = group.members.filter((m) => m.id !== f.id && !chosen.has(m.id)).length;
                  const locked = !on && othersLeft === 0;
                  const linked = f.links > 1;
                  return (
                    <div key={f.id} className={`member${isKeep ? " keep" : ""}`}>
                      <Icon name={isKeep ? "keep" : CATEGORY_ICON[f.category] ?? "files"} size={24} />
                      <div className="grow">
                        <div className="path" style={{ fontWeight: 650 }}>{f.display}</div>
                        <div className="muted" style={{ fontSize: 13 }}>
                          {isKeep ? KEEP_REASON[group.reason] : `${place(f, roots)} · copia redundante`}
                          {linked ? " · enlace físico: retirarlo no libera espacio" : ""}
                        </div>
                        <strong className="num">{bytes(f.size)}</strong>
                      </div>
                      <button className="btn" aria-pressed={on} disabled={locked || linked} onClick={() => toggle(f.id, f.size)}
                        title={locked ? "Se conserva al menos una copia de cada grupo" : undefined}>
                        <Icon name={on ? "select" : isKeep ? "keep" : "minus"} />
                        {on ? "Seleccionada" : locked ? "Se conserva" : isKeep ? "Conservar" : "Sin seleccionar"}
                      </button>
                    </div>
                  );
                })}
              </div>
              <p className="note">Se conserva al menos una copia independiente de este grupo. La sugerencia prioriza la copia fuera de Descargas y, si no, la más antigua.</p>
            </>
          )}
        </section>
      </div>
      <section className="panel" style={{ flexDirection: "row", alignItems: "center", padding: "10px 12px 10px 20px" }} aria-live="polite">
        <strong className="grow" style={{ fontSize: 17 }}>
          {count(chosen.size)} {chosen.size === 1 ? "archivo seleccionado" : "archivos seleccionados"} · {bytes(selectedBytes)} potenciales
        </strong>
        {chosen.size > 0 && <button className="btn" onClick={() => setChosen(new Map())}>Quitar selección</button>}
        <button className="btn btn-primary btn-wide" disabled={!chosen.size || busy} onClick={submit}><Icon name="arrow" />Revisar selección</button>
      </section>
    </div>
  );
}
