import { useState } from "react";
import { Icon } from "../Icon";
import { api, errorText, type OpResult, type Plan } from "../lib/api";
import { bytes, clock, count } from "../lib/format";
import { ErrorBox, PageHead, useApp } from "../ui";

const OUTCOME: Record<OpResult["outcome"]["status"], string> = {
  cached: "En la caché de borrado", trashed: "En la papelera del sistema", moved: "Movido",
  blocked: "Bloqueado · sin cambios", failed: "Error · sin cambios",
};

export default function Confirm({ plan, onBack, onDone }: { plan: Plan; onBack: () => void; onDone: () => void }) {
  const { go } = useApp();
  const [results, setResults] = useState<OpResult[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const cleanup = plan.ops[0]?.action.kind === "cache";
  const n = plan.ops.length;

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      setResults(await api.execute(plan.id));
      onDone();
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  if (results) {
    const ok = results.filter((r) => ["cached", "trashed", "moved"].includes(r.outcome.status)).length;
    return (
      <div className="page">
        <PageHead title={ok === results.length ? "Hecho." : "Terminado con avisos."} sub={`${count(ok)} de ${count(results.length)} operaciones aplicadas. Las demás no han cambiado nada.`} />
        <section className="panel grow">
          <h2 className="panel-title">Resultado por archivo</h2>
          <div className="table-wrap">
            <table className="table">
              <thead><tr><th>Archivo</th><th>Resultado</th><th>Tamaño</th></tr></thead>
              <tbody>
                {results.map((r) => (
                  <tr key={r.file}>
                    <td><div className="path name">{r.display}</div>
                      {"detail" in r.outcome && r.outcome.status !== "cached" && <div className="muted path">{r.outcome.detail}</div>}</td>
                    <td>{OUTCOME[r.outcome.status]}</td>
                    <td className="num">{bytes(r.size)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {cleanup && <p className="note">Puedes restaurar cualquier archivo desde Historial → Caché de borrado.</p>}
          <div className="row">
            <button className="btn btn-wide" onClick={() => go(cleanup ? "duplicates" : "organize")}><Icon name="back" />Volver</button>
            {cleanup && <button className="btn btn-primary btn-wide" onClick={() => go("history")}><Icon name="history" />Ver historial</button>}
          </div>
        </section>
      </div>
    );
  }

  const keeps = new Map<number, string>();
  for (const op of plan.ops) if (op.action.kind === "cache") keeps.set(op.action.keep, op.action.keep_display);

  return (
    <div className="page">
      <PageHead title="Confirma antes de cambiar nada."
        sub={cleanup ? "Revisa exactamente qué se moverá a la caché de borrado y qué copia se conservará." : "Revisa el origen y el destino de cada archivo antes de moverlo."} />
      {error && <ErrorBox message={error} />}
      <section className="panel" style={{ gap: 10 }}>
        <div className="row" style={{ gap: 18 }}>
          <Icon name={cleanup ? "trash" : "move"} size={34} />
          <h2 className="panel-title-lg">{count(n)} {n === 1 ? "archivo seleccionado" : "archivos seleccionados"}</h2>
        </div>
        {cleanup ? (
          <>
            <div className="row" style={{ gap: 40 }}><span className="big num">{bytes(plan.total_bytes)}</span><span style={{ fontSize: 18, fontWeight: 500 }}>potencialmente recuperables</span></div>
            <p className="note">Los archivos van a la caché de borrado y puedes restaurarlos desde Historial. El espacio se libera cuando salen de la caché.</p>
          </>
        ) : <p className="note">Ningún archivo se sobrescribe: si el destino ya existe al ejecutar, ese movimiento se bloquea.</p>}
      </section>
      <section className="panel grow" aria-labelledby="plan-title">
        <h2 className="panel-title" id="plan-title">Plan de cambios</h2>
        <div className="table-wrap">
          <table className="table">
            <thead><tr><th style={{ width: 230 }}>Acción</th><th>Archivo / ubicación</th><th style={{ width: 120 }}>Tamaño</th></tr></thead>
            <tbody>
              {[...keeps].map(([id, display]) => (
                <tr key={`k${id}`}><td className="name"><span className="row"><Icon name="keep" />Conservar</span></td><td className="path">{display}</td><td /></tr>
              ))}
              {plan.ops.map((op) => (
                <tr key={op.file}>
                  <td className="name"><span className="row"><Icon name={cleanup ? "trash" : "move"} />{cleanup ? "Mover a la caché" : "Mover"}</span></td>
                  <td className="path">{op.display}{op.action.kind === "move" && <div className="muted">→ {op.action.to_display}</div>}</td>
                  <td className="num">{bytes(op.size)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="note">Se volverá a verificar cada archivo justo antes de actuar. El plan caduca a las {clock(plan.created_at + 15 * 60)}.</p>
      </section>
      <div className="spread">
        <button className="btn btn-wide" disabled={busy} onClick={onBack}><Icon name="back" />Volver a revisar</button>
        <button className="btn btn-primary btn-wide" style={{ minHeight: 50, minWidth: 340 }} disabled={busy} onClick={run}>
          <Icon name="check" />{busy ? "Aplicando…" : cleanup ? "Confirmar envío a la caché" : "Confirmar movimientos"}
        </button>
      </div>
    </div>
  );
}
