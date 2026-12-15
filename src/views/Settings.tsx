import { useEffect, useState, type ReactNode } from "react";
import { Icon, type IconName } from "../Icon";
import { api, errorText, type Settings as Data } from "../lib/api";
import { ErrorBox, PageHead, useApp, useLoad } from "../ui";

function Group({ icon, title, rows, children }: { icon: IconName; title: string; rows: [string, string][]; children?: ReactNode }) {
  return (
    <section className="panel" aria-labelledby={`set-${icon}`}>
      <div className="row" style={{ gap: 12 }}><Icon name={icon} size={26} /><h2 className="panel-title-lg" id={`set-${icon}`}>{title}</h2></div>
      <dl className="list-rows" style={{ margin: 0 }}>
        {rows.map(([k, v]) => (
          <div key={k} className="list-row spread" style={{ padding: "14px 0" }}><dt>{k}</dt><dd style={{ margin: 0, fontWeight: 700 }}>{v}</dd></div>
        ))}
      </dl>
      {children}
    </section>
  );
}

export default function Settings() {
  const { notify } = useApp();
  const { data, error } = useLoad(api.settings, []);
  const [form, setForm] = useState<Data | null>(null);
  useEffect(() => { if (data) setForm(data); }, [data]);

  const save = async () => {
    if (!form) return;
    try {
      setForm(await api.saveSettings(form));
      notify("Límites de la caché guardados.");
    } catch (e) {
      notify(errorText(e));
    }
  };

  return (
    <div className="page">
      <PageHead title="Configura el comportamiento de FMF." sub="Controla el alcance del análisis y las reglas de conservación." />
      {error && <ErrorBox message={error} />}
      <div className="cols cols-2">
        <Group icon="scan" title="Análisis" rows={[
          ["Carpetas del sistema", "Excluir"], ["Enlaces simbólicos y puntos de unión", "No seguir"],
          ["Archivos solo en la nube", "Omitir"], ["Archivos del análisis", "Solo lectura"],
        ]} />
        <Group icon="keep" title="Conservación" rows={[
          ["Preferir copias fuera de Descargas", "Activado"], ["Si empatan", "La más antigua"],
          ["Conservar una copia", "Obligatorio"], ["Similares", "Nunca se retiran"],
        ]} />
        <Group icon="lock" title="Operaciones" rows={[
          ["Destino de eliminación", "Caché de borrado"], ["Confirmación de cambios", "Obligatoria"], ["Borrado permanente", "Deshabilitado"],
        ]}>
          {form && (
            <div className="spread" style={{ alignItems: "flex-end", flexWrap: "wrap" }}>
              <div className="row" style={{ gap: 16, alignItems: "flex-end" }}>
                <label className="field"><span className="caps">Tamaño máximo (GB)</span>
                  <input className="input num" type="number" min={0.5} max={1000} step={0.5} value={form.cache_max_gb}
                    onChange={(e) => setForm({ ...form, cache_max_gb: Number(e.target.value) })} /></label>
                <label className="field"><span className="caps">Días en la caché</span>
                  <input className="input num" type="number" min={1} max={365} step={1} value={form.cache_max_days}
                    onChange={(e) => setForm({ ...form, cache_max_days: Math.round(Number(e.target.value)) })} /></label>
              </div>
              <button className="btn btn-primary" disabled={!data || (form.cache_max_gb === data.cache_max_gb && form.cache_max_days === data.cache_max_days)} onClick={save}>
                <Icon name="check" />Guardar límites
              </button>
            </div>
          )}
        </Group>
        <Group icon="appearance" title="Apariencia" rows={[["Tema", "Claro"], ["Idioma", "Español"], ["Unidades", "KB / MB / GB (base 1024)"]]}>
          <p className="note">FindMyFile funciona sin conexión: no envía datos, no usa cuentas ni telemetría.</p>
        </Group>
      </div>
    </div>
  );
}
