import { useEffect, useState } from "react";
import { Icon, fileIcon } from "../Icon";
import { api, type ContextChoice } from "../lib/api";
import { bytes, count, date, plural } from "../lib/format";
import { Empty, ErrorBox, NoResults, PageHead, place, useApp, useLoad } from "../ui";

const CHOICES: { id: ContextChoice; label: string; saved: string }[] = [
  { id: "versions", label: "Versiones diferentes", saved: "Marcado como versiones del mismo archivo. FindMyFile no las trata como copias." },
  { id: "independent", label: "Archivos independientes", saved: "Descartado: este grupo ya no se sugiere ni se cuenta." },
  { id: "later", label: "Revisar después", saved: "Pendiente de revisar más tarde." },
];

export default function Similar() {
  const { status, version, nav, notify, fail } = useApp();
  const [at, setAt] = useState<{ index: number; file: number | null; hidden: boolean }>({ index: 0, file: nav.file ?? null, hidden: false });
  const ready = Boolean(status?.has_results);
  const { data, error, reload } = useLoad(() => (ready ? api.similar(at.index, at.file, at.hidden) : Promise.resolve(null)), [at, version, ready]);
  const [choice, setChoice] = useState<ContextChoice | null>(null);
  const group = data?.group ?? null;
  useEffect(() => { setChoice(group?.context ?? null); }, [group?.key, group?.context]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;
  const move = (index: number) => setAt({ index, file: null, hidden: at.hidden });
  const save = () => {
    if (!group || !choice) return;
    api.saveContext(group.key, choice).then(() => {
      notify(choice === "independent"
        ? "Grupo descartado: no se volverá a sugerir. Puedes recuperarlo en «Ver descartados»."
        : "Contexto guardado. No se ha cambiado ningún archivo.");
      if (at.file !== null && data) move(data.index); else reload();
    }, fail);
  };
  const unread = group?.members.some((f) => f.unverified);

  return (
    <div className="page">
      <PageHead title="Parecidos no significa idénticos."
        sub={at.hidden ? `${plural(data?.total ?? 0, "grupo descartado", "grupos descartados")} por ti.` : `${plural(data?.total ?? 0, "grupo necesita", "grupos necesitan")} contexto. No se incluyen en el espacio recuperable.`} />
      {error && <ErrorBox message={error} />}
      <section className="panel banner">
        <Icon name="warning" size={22} />
        <strong className="grow">{unread
          ? "Estos archivos tienen nombres parecidos. Alguno no se pudo leer: no se sabe si su contenido coincide."
          : "Estos archivos tienen nombres parecidos, pero su contenido no coincide."}</strong>
        {data && data.total > 1 && (
          <div className="row">
            <button className="btn btn-sm" disabled={data.index === 0} onClick={() => move(data.index - 1)} aria-label="Grupo anterior"><Icon name="back" size={16} /></button>
            <span className="num muted">Grupo {count(data.index + 1)} de {count(data.total)}</span>
            <button className="btn btn-sm" disabled={data.index + 1 >= data.total} onClick={() => move(data.index + 1)} aria-label="Grupo siguiente"><Icon name="arrow" size={16} /></button>
          </div>
        )}
        {data && (data.hidden > 0 || at.hidden) && (
          <button className="btn btn-sm" onClick={() => setAt({ index: 0, file: null, hidden: !at.hidden })}>
            {at.hidden ? "Volver a los pendientes" : `Ver descartados (${count(data.hidden)})`}
          </button>
        )}
      </section>
      {data && !group && (
        <section className="panel grow"><Empty icon="similar-groups" title={at.hidden ? "No hay grupos descartados" : "No hay archivos parecidos pendientes"}
          text={at.hidden ? "Aquí aparecen los grupos que marques como archivos independientes." : "Ningún otro grupo de nombres parecidos con contenido distinto en las carpetas analizadas."} /></section>
      )}
      {group && (
        <>
          <div className="cols cols-2" style={{ flex: "none" }}>
            {group.members.map((f) => (
              <article key={f.id} className="panel" style={{ gap: 18 }}>
                <div className="row" style={{ gap: 16 }}>
                  <Icon name={fileIcon(f)} size={42} />
                  <h2 className="panel-title-lg path">{f.name}</h2>
                </div>
                <div><div className="caps">Ubicación</div><div style={{ fontSize: 17 }} className="path">{place(f, status.roots)}</div></div>
                <div className="halves">
                  <div><div className="caps">Tamaño</div><div className="metric num" style={{ fontSize: 24 }}>{bytes(f.size)}</div></div>
                  <div><div className="caps">Modificado</div><div style={{ fontSize: 18, fontWeight: 650 }}>{date(f.modified)}</div></div>
                </div>
                {f.unverified && <p className="note row"><Icon name="warning" />No se pudo leer durante el análisis</p>}
                <Reveal id={f.id} name={f.name} />
              </article>
            ))}
          </div>
          <section className="panel" aria-labelledby="ctx-title">
            <div>
              <h2 className="panel-title-lg" id="ctx-title">¿Son versiones del mismo archivo?</h2>
              <p className="note" style={{ marginTop: 4 }}>Indica el contexto antes de decidir. No se realizará ningún cambio.</p>
            </div>
            <div className="spread wrap" style={{ alignItems: "flex-end" }}>
              <div className="segmented" role="group" aria-label="Contexto">
                {CHOICES.map((c) => (
                  <button key={c.id} className="btn" style={{ minWidth: 220, justifyContent: "center" }} aria-pressed={choice === c.id} onClick={() => setChoice(c.id)}>{c.label}</button>
                ))}
              </div>
              <button className="btn btn-primary btn-wide" disabled={!choice || choice === group.context} onClick={save}><Icon name="check" />Guardar contexto</button>
            </div>
            {group.context && <p className="note">{CHOICES.find((c) => c.id === group.context)?.saved}</p>}
          </section>
        </>
      )}
    </div>
  );
}

function Reveal({ id, name }: { id: number; name: string }) {
  const { reveal } = useApp();
  return <button className="btn btn-block" aria-label={`Abrir ubicación de ${name}`} onClick={() => reveal({ kind: "file", id })}><Icon name="reveal" />Abrir ubicación</button>;
}
