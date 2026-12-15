import { useEffect, useState } from "react";
import { Icon, CATEGORY_ICON } from "../Icon";
import { api, errorText, type ContextChoice } from "../lib/api";
import { bytes, count, date } from "../lib/format";
import { Empty, ErrorBox, NoResults, PageHead, place, useApp, useLoad } from "../ui";

const CHOICES: { id: ContextChoice; label: string; saved: string }[] = [
  { id: "versions", label: "Versiones diferentes", saved: "Marcado como versiones del mismo archivo. Revisa cuál conservar: FindMyFile no las trata como copias." },
  { id: "independent", label: "Archivos independientes", saved: "Marcado como archivos independientes. No se volverán a sugerir como relacionados." },
  { id: "later", label: "Revisar después", saved: "Pendiente de revisar más tarde." },
];

export default function Similar() {
  const { status, version, nav, notify } = useApp();
  const { data, error, reload } = useLoad(api.similar, [version]);
  const [index, setIndex] = useState(0);
  const [choice, setChoice] = useState<ContextChoice | null>(null);

  useEffect(() => {
    if (!data || nav.file === undefined) return;
    const i = data.findIndex((g) => g.members.some((m) => m.id === nav.file));
    if (i >= 0) setIndex(i);
  }, [data, nav.file]);

  const group = data?.[Math.min(index, Math.max(0, (data?.length ?? 1) - 1))];
  useEffect(() => { setChoice(group?.context ?? null); }, [group?.key, group?.context]);

  if (!status?.has_results) return <div className="page"><NoResults /></div>;

  const save = async () => {
    if (!group || !choice) return;
    try {
      await api.saveContext(group.key, choice);
      notify("Contexto guardado. No se ha cambiado ningún archivo.");
      reload();
    } catch (e) {
      notify(errorText(e));
    }
  };

  return (
    <div className="page">
      <PageHead title="Parecidos no significa idénticos." sub={`${count(data?.length ?? 0)} grupos necesitan contexto. No se incluyen en el espacio recuperable.`} />
      {error && <ErrorBox message={error} />}
      <section className="panel banner" style={{ flexDirection: "row", padding: "14px 18px" }}>
        <Icon name="warning" size={22} />
        <strong className="grow">Estos archivos tienen nombres parecidos, pero su contenido no coincide.</strong>
        {data && data.length > 1 && (
          <div className="row">
            <button className="btn btn-sm" disabled={index === 0} onClick={() => setIndex((i) => i - 1)} aria-label="Grupo anterior"><Icon name="back" size={16} /></button>
            <span className="num muted">Grupo {index + 1} de {data.length}</span>
            <button className="btn btn-sm" disabled={index + 1 >= data.length} onClick={() => setIndex((i) => i + 1)} aria-label="Grupo siguiente"><Icon name="arrow" size={16} /></button>
          </div>
        )}
      </section>
      {data && !data.length && (
        <section className="panel grow"><Empty icon="similar-groups" title="No hay archivos parecidos" text="Ningún grupo de nombres parecidos con contenido distinto en las carpetas analizadas." /></section>
      )}
      {group && (
        <>
          <div className="cols cols-2" style={{ flex: "none" }}>
            {group.members.map((f) => (
              <article key={f.id} className="panel" style={{ gap: 18 }}>
                <div className="row" style={{ gap: 16 }}>
                  <Icon name={CATEGORY_ICON[f.category] ?? "files"} size={42} />
                  <h2 className="panel-title-lg path">{f.name}</h2>
                </div>
                <div><div className="caps">Ubicación</div><div style={{ fontSize: 17 }} className="path">{place(f, status.roots)}</div></div>
                <div className="cols-2" style={{ display: "grid" }}>
                  <div><div className="caps">Tamaño</div><div className="metric num" style={{ fontSize: 24 }}>{bytes(f.size)}</div></div>
                  <div><div className="caps">Modificado</div><div style={{ fontSize: 18, fontWeight: 650 }}>{date(f.modified)}</div></div>
                </div>
                <button className="btn btn-block" onClick={() => api.reveal(f.id).catch((e: unknown) => notify(errorText(e)))}><Icon name="reveal" />Abrir ubicación</button>
              </article>
            ))}
          </div>
          <section className="panel" aria-labelledby="ctx-title">
            <div>
              <h2 className="panel-title-lg" id="ctx-title">¿Son versiones del mismo archivo?</h2>
              <p className="note" style={{ marginTop: 4 }}>Indica el contexto antes de decidir. No se realizará ningún cambio.</p>
            </div>
            <div className="spread" style={{ alignItems: "flex-end", flexWrap: "wrap" }}>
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
