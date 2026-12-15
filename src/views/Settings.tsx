import { useEffect, useState, type ReactNode } from "react";
import { Icon, type IconName } from "../Icon";
import { api, type Settings as Data } from "../lib/api";
import { DEFAULT_IDENTITY, findIdentity } from "../lib/identity";
import { ErrorBox, PageHead, useApp, useLoad } from "../ui";
import Identities from "./Identities";

function Group({ icon, title, rows, children }: { icon: IconName; title: string; rows: [string, string][]; children?: ReactNode }) {
  return (
    <section className="panel" aria-labelledby={`set-${icon}`}>
      <div className="row" style={{ gap: 12 }}><Icon name={icon} size={26} /><h2 className="panel-title-lg" id={`set-${icon}`}>{title}</h2></div>
      <dl className="list-rows" style={{ margin: 0 }}>
        {rows.map(([k, v]) => (
          <div key={k} className="list-row spread" style={{ padding: "14px 0" }}><dt>{k}</dt><dd style={{ margin: 0, fontWeight: 700, textAlign: "right" }}>{v}</dd></div>
        ))}
      </dl>
      {children}
    </section>
  );
}

export default function Settings() {
  const { notify, fail, identity, setIdentity } = useApp();
  const { data, error, reload } = useLoad(api.settings, []);
  const [form, setForm] = useState<Data | null>(null);
  useEffect(() => { if (data) setForm(data); }, [data]);

  const save = () => {
    if (!form) return;
    api.saveLimits(form.cache_max_gb, form.cache_max_days).then(() => { reload(); notify("Límites de la caché guardados."); }, fail);
  };

  return (
    <div className="page">
      <PageHead title="Configura el comportamiento de FMF." sub="Consulta las reglas del análisis y elige la apariencia." />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-2" style={{ flex: "none" }}>
        <Group icon="scan" title="Análisis" rows={[
          ["Carpetas del sistema", "Se excluyen"], ["Enlaces y puntos de unión", "No se siguen"],
          ["Archivos solo en la nube", "Se omiten"], ["Archivos analizados", "Solo lectura"],
        ]} />
        <Group icon="keep" title="Conservación" rows={[
          ["Preferencia", "Fuera de Descargas"], ["Si empatan", "La más antigua"],
          ["Conservar una copia", "Obligatorio"], ["Similares", "Nunca se retiran"],
        ]} />
        <Group icon="lock" title="Operaciones" rows={[
          ["Destino de lo que retiras", "Caché de borrado"], ["Confirmación de cambios", "Obligatoria"], ["Borrado permanente", "No existe"],
        ]}>
          {form && (
            <div className="spread wrap" style={{ alignItems: "flex-end" }}>
              <div className="row wrap" style={{ gap: 16, alignItems: "flex-end" }}>
                <label className="field"><span className="caps">Tamaño máximo (GB)</span>
                  <input className="input num" type="number" min={0.5} max={1000} step={0.5} value={form.cache_max_gb}
                    onChange={(e) => setForm({ ...form, cache_max_gb: Number(e.target.value) })} /></label>
                <label className="field"><span className="caps">Avisar tras (días)</span>
                  <input className="input num" type="number" min={1} max={365} step={1} value={form.cache_max_days}
                    onChange={(e) => setForm({ ...form, cache_max_days: Math.round(Number(e.target.value)) })} /></label>
              </div>
              <button className="btn btn-primary" disabled={!data || (form.cache_max_gb === data.cache_max_gb && form.cache_max_days === data.cache_max_days)} onClick={save}>
                <Icon name="check" />Guardar límites
              </button>
            </div>
          )}
        </Group>
        <Group icon="appearance" title="Apariencia" rows={[["Identidad", identity.name], ["Idioma", "Español"], ["Unidades", "KB / MB / GB (base 1024)"]]}>
          <div className="spread wrap">
            <p className="note">El cambio es inmediato y se recuerda al cerrar.</p>
            <button className="btn" disabled={identity.id === DEFAULT_IDENTITY} onClick={() => setIdentity(DEFAULT_IDENTITY)}>
              <Icon name="refresh" />Restaurar {findIdentity(DEFAULT_IDENTITY).name}
            </button>
          </div>
        </Group>
      </div>
      <Identities />
      <p className="note">FindMyFile funciona sin conexión: no envía datos, no usa cuentas ni telemetría.</p>
    </div>
  );
}
