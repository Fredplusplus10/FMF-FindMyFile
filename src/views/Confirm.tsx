import { useState } from "react";
import { Icon } from "../Icon";
import { api, errorText, PAGE_SIZE, type Execution, type OpResult, type Plan } from "../lib/api";
import { bytes, clock, count, plural } from "../lib/format";
import { ErrorBox, PageHead, Pager, WriteBlock, useApp } from "../ui";

const OUTCOME: Record<OpResult["outcome"]["status"], string> = {
  cached: "En la caché de borrado", moved: "Movido", blocked: "Bloqueado · sin cambios",
};

export default function Confirm({ plan, onBack }: { plan: Plan; onBack: () => void }) {
  const { go, status, refresh, fail } = useApp();
  const [done, setDone] = useState<Execution | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [page, setPage] = useState(0);
  const onPage = <T,>(rows: T[]) => rows.slice(page * PAGE_SIZE, (page + 1) * PAGE_SIZE);
  const cleanup = plan.ops[0]?.action.kind === "cache";
  const n = plan.ops.length;

  const run = async () => {
    setBusy(true);
    setError(null);
    try {
      setDone(await api.execute(plan.id));
      setPage(0);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
      refresh();
    }
  };
  const stop = () => {
    setStopping(true);
    api.cancel().catch(fail);
  };

  if (done) {
    const blocked = done.results.filter((r) => r.outcome.status === "blocked");
    const ok = done.results.length - blocked.length;
    // What did not happen comes first.
    const results = [...blocked, ...done.results.filter((r) => r.outcome.status !== "blocked")];
    return (
      <div className="page">
        <PageHead key="done" focus title={ok === done.results.length ? "Hecho." : "Terminado con avisos."}
          sub={`${count(ok)} de ${plural(done.results.length, "operación aplicada", "operaciones aplicadas")}.${ok < done.results.length ? " Las demás no han cambiado nada." : ""}`} />
        {done.warning && <ErrorBox message={done.warning} />}
        <section className="panel grow">
          <div className="spread wrap"><h2 className="panel-title">Resultado por archivo</h2><Pager page={page} total={results.length} onPage={setPage} /></div>
          <div className="table-wrap">
            <table className="table">
              <thead><tr><th>Archivo</th><th>Resultado</th><th>Tamaño</th></tr></thead>
              <tbody>
                {onPage(results).map((r) => (
                  <tr key={r.file}>
                    <td><div className="path name">{r.display}</div>
                      {r.outcome.status !== "cached" && <div className="muted path">{r.outcome.detail}</div>}</td>
                    <td>{OUTCOME[r.outcome.status]}</td>
                    <td className="num">{bytes(r.size)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {cleanup && ok > 0 && <p className="note">Los archivos retirados siguen en el disco, en la caché de borrado. Puedes devolverlos a su sitio desde Historial mientras no vacíes esa carpeta.</p>}
          <div className="row wrap">
            <button className="btn btn-wide" onClick={() => go(cleanup ? "duplicates" : "organize")}><Icon name="back" />Volver</button>
            <button className="btn btn-primary btn-wide" onClick={() => go("history")}><Icon name="history" />Ver historial</button>
          </div>
        </section>
      </div>
    );
  }

  const keeps = new Map<number, string>();
  for (const op of plan.ops) if (op.action.kind === "cache") keeps.set(op.action.keep, op.action.keep_display);
  const rows = [...[...keeps].map(([id, display]) => ({ id, display, op: null })), ...plan.ops.map((op) => ({ id: op.file, display: op.display, op }))];

  return (
    <div className="page">
      <PageHead focus title="Confirma antes de cambiar nada."
        sub={cleanup ? "Revisa exactamente qué se moverá a la caché de borrado y qué copia se conservará." : "Revisa el origen y el destino de cada archivo antes de moverlo."} />
      <WriteBlock />
      {error && <ErrorBox message={error} />}
      <section className="panel" style={{ gap: 10 }}>
        <div className="row" style={{ gap: 18 }}>
          <Icon name={cleanup ? "trash" : "move"} size={34} />
          <h2 className="panel-title-lg">{plural(n, "archivo seleccionado", "archivos seleccionados")}</h2>
        </div>
        {cleanup ? (
          <>
            <div className="row wrap" style={{ gap: 40 }}><span className="big num">{bytes(plan.total_bytes)}</span><span style={{ fontSize: 18, fontWeight: 500 }}>potencialmente recuperables</span></div>
            <p className="note">Los archivos pasan a la caché de borrado y se pueden restaurar desde Historial. El espacio no se libera hasta que tú vacíes esa carpeta: FindMyFile nunca borra archivos.</p>
          </>
        ) : <p className="note">Ningún archivo se sobrescribe: si el destino ya existe al ejecutar, ese movimiento se bloquea.</p>}
      </section>
      <section className="panel grow" aria-labelledby="plan-title">
        <div className="spread wrap"><h2 className="panel-title" id="plan-title">Plan de cambios</h2><Pager page={page} total={rows.length} onPage={setPage} /></div>
        <div className="table-wrap">
          <table className="table">
            <thead><tr><th style={{ width: 200 }}>Acción</th><th>Archivo / ubicación</th><th style={{ width: 120 }}>Tamaño</th></tr></thead>
            <tbody>
              {onPage(rows).map(({ id, display, op }) => op ? (
                <tr key={id}>
                  <td className="name"><span className="row"><Icon name={cleanup ? "trash" : "move"} />{cleanup ? "Mover a la caché" : "Mover"}</span></td>
                  <td><PathLink id={id} display={display} />{op.action.kind === "move" && <div className="muted path">→ {op.action.to_display}</div>}</td>
                  <td className="num">{bytes(op.size)}</td>
                </tr>
              ) : (
                <tr key={id}><td className="name"><span className="row"><Icon name="keep" />Conservar</span></td><td><PathLink id={id} display={display} /></td><td /></tr>
              ))}
            </tbody>
          </table>
        </div>
        <p className="note">Se volverá a verificar cada archivo justo antes de actuar. El plan caduca a las {clock(plan.created_at + 15 * 60)}.</p>
      </section>
      <div className="spread wrap">
        {busy
          ? <button className="btn btn-wide" disabled={stopping} onClick={stop}><Icon name="close" />{stopping ? "Deteniendo…" : "Detener"}</button>
          : <button className="btn btn-wide" onClick={onBack}><Icon name="back" />Volver a revisar</button>}
        <button className="btn btn-primary btn-confirm" disabled={busy || Boolean(status?.write_block)} onClick={run}>
          <Icon name="check" />{busy ? "Aplicando…" : cleanup ? "Confirmar envío a la caché" : "Confirmar movimientos"}
        </button>
      </div>
    </div>
  );
}

function PathLink({ id, display }: { id: number; display: string }) {
  const { reveal } = useApp();
  return <button className="link-btn plain path" title="Abrir ubicación" onClick={() => reveal({ kind: "file", id })}>{display}</button>;
}
