import { Icon, type IconName } from "../Icon";
import { api, errorText, type Phase, type Progress } from "../lib/api";
import { count } from "../lib/format";
import { PageHead, useApp } from "../ui";

const PHASES: { id: Phase; title: string; tile: string; detail: string; icon: IconName }[] = [
  { id: "enumerating", title: "Buscando archivos", tile: "Enumerar archivos", detail: "Lectura de carpetas", icon: "folder" },
  { id: "grouping", title: "Agrupando por tamaño", tile: "Agrupar por tamaño", detail: "Candidatos con el mismo tamaño", icon: "group-size" },
  { id: "verifying", title: "Verificando coincidencias", tile: "Verificar contenido", detail: "Comparación del contenido", icon: "check" },
  { id: "done", title: "Preparando resultados", tile: "Preparar resultados", detail: "Resumen y sugerencias", icon: "groups" },
];

export default function Scanning({ progress }: { progress: Progress | null }) {
  const { notify } = useApp();
  const phase = progress?.phase ?? "enumerating";
  const index = PHASES.findIndex((p) => p.id === phase);
  const current = PHASES[index]!;
  // Only the verification phase has a known total; elsewhere we never invent a percentage.
  const pct = progress && progress.total > 0 ? Math.min(100, Math.floor((progress.done / progress.total) * 100)) : null;

  return (
    <div className="page">
      <PageHead title="Analizando tus archivos." sub="Puedes cancelar el análisis sin modificar los archivos." />
      <section className="panel" style={{ padding: "26px 22px", gap: 20 }} aria-live="polite">
        <div className="row" style={{ gap: 22 }}>
          <Icon name="scan" size={56} />
          <div>
            <h2 className="panel-title-lg" style={{ fontSize: 28 }}>{current.title}</h2>
            <p className="note" style={{ fontSize: 15 }}>Fase {index + 1} de 4 · {current.detail}</p>
          </div>
        </div>
        <div
          className={`meter${pct === null ? " indeterminate" : ""}`}
          role="progressbar"
          aria-label="Progreso del análisis"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={pct ?? undefined}
        >
          <div style={pct === null ? undefined : { width: `${pct}%` }} />
        </div>
        <div className="spread">
          <span className="big" style={{ fontSize: 35 }}>{pct === null ? "—" : `${pct} %`}</span>
          <strong className="num" style={{ fontSize: 16 }}>
            {progress && progress.total > 0
              ? `${count(progress.done)} / ${count(progress.total)} archivos por verificar`
              : `${count(progress?.files ?? 0)} archivos encontrados`}
          </strong>
        </div>
        <div>
          <button className="btn btn-wide" onClick={() => api.cancelScan().catch((e: unknown) => notify(errorText(e)))}>
            <Icon name="close" />Cancelar
          </button>
        </div>
      </section>
      <section className="panel" aria-labelledby="phases-title">
        <h2 className="panel-title" id="phases-title">Progreso por fase</h2>
        <ol className="phases" style={{ listStyle: "none", margin: 0, padding: 0 }}>
          {PHASES.map((p, i) => (
            <li key={p.id} className={`phase${i === index ? " current" : ""}`} aria-current={i === index ? "step" : undefined}>
              <Icon name={p.icon} size={28} />
              <h3>{p.tile}</h3>
              <span className="muted">{i < index ? "Completado" : i === index ? "En curso" : "Pendiente"}</span>
            </li>
          ))}
        </ol>
      </section>
    </div>
  );
}
