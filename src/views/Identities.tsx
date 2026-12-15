// Gallery of chromatic identities. Every card has the same layout and is painted only with the
// colours of its own identity.
import type { CSSProperties } from "react";
import { Icon } from "../Icon";
import { appIconOf, logoOf, previewOf } from "../lib/brandFiles";
import { IDENTITIES, identityVars, type Identity } from "../lib/identity";
import { useApp } from "../ui";

export default function Identities() {
  const { identity, setIdentity } = useApp();
  return (
    <section className="panel" aria-labelledby="ids-title">
      <div>
        <h2 className="panel-title-lg" id="ids-title">Identidades</h2>
        <p className="note" style={{ marginTop: 4 }}>Cambian los colores, el logotipo y el icono. La distribución y las funciones son las mismas.</p>
      </div>
      <div className="identities" role="radiogroup" aria-labelledby="ids-title">
        {IDENTITIES.map((i) => <Card key={i.id} identity={i} on={i.id === identity.id} onPick={() => setIdentity(i.id)} />)}
      </div>
    </section>
  );
}

function Card({ identity: i, on, onPick }: { identity: Identity; on: boolean; onPick: () => void }) {
  const colours = [i.swatches.primary, i.swatches.secondary, i.swatches.complementary, ...(i.swatches.origin ?? [])];
  return (
    <label className="identity">
      <input type="radio" className="sr-only" name="identity" value={i.id} checked={on} onChange={onPick} aria-describedby={`id-${i.id}`} aria-label={i.name} />
      <span className="identity-card" data-on={on} style={{ ...identityVars(i), colorScheme: i.scheme } as CSSProperties}>
        <span className="spread">
          <span className="row" style={{ gap: 12 }}><img src={appIconOf(i.id)} alt="" width={40} height={40} /><img src={logoOf(i.id)} alt="" height={26} /></span>
          <span className={`pill${on ? " solid" : ""}`}>{on ? "En uso" : "Elegir"}</span>
        </span>
        <span><strong className="panel-title">{i.name}</strong><span className="muted" id={`id-${i.id}`} style={{ display: "block", marginTop: 2, minHeight: "4.35em" }}>{i.description}</span></span>
        <img className="identity-shot" src={previewOf(i.id)} alt="" loading="lazy" width={660} height={430} />
        <span className="identity-sample" aria-hidden="true">
          <span className="row"><span className="btn btn-sm btn-primary"><Icon name="scan" size={16} />Analizar</span><span className="btn btn-sm">Lista</span></span>
          <span className="identity-mini"><Icon name="duplicates" size={20} /><span className="grow"><strong>3 archivos</strong><span className="muted" style={{ display: "block", fontSize: 12 }}>2 copias</span></span></span>
          <span className="identity-chart">{["var(--selection)", 1, 2, 3, 4].map((c) => <span key={c} style={{ background: typeof c === "number" ? `var(--chart-series-${c})` : c }} />)}</span>
        </span>
        <span className="row" aria-hidden="true" style={{ gap: 6 }}>{colours.map((c) => <span key={c} className="swatch" style={{ background: c }} title={c} />)}</span>
      </span>
    </label>
  );
}
