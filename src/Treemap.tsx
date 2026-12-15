// Proportional map and its equivalent list. A cell is exactly as large as its share: the line is
// painted inside it and the label is clipped, so neither can enlarge a small one.
import { useLayoutEffect, useRef, useState } from "react";
import { Icon, type IconName } from "./Icon";
import { bytes, count, percent } from "./lib/format";
import { squarify } from "./lib/treemap";

export interface Tile { key: string; label: string; bytes: number; copies: number; icon: IconName }
interface Props { tiles: Tile[]; total: number; selected: string | null; onSelect: (key: string) => void; label: string }

export function Treemap({ tiles, total, selected, onSelect, label, stacked = false }: Props & { stacked?: boolean }) {
  const box = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => e && setSize({ w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  let tone = 0;
  return (
    <div ref={box} className="treemap" role="group" aria-label={label}>
      {squarify(tiles, (t) => t.bytes, size.w, size.h).map(({ item: t, x, y, w, h }) => (
        <button key={t.key} className={`cell${stacked ? " stacked" : ""}${w < 130 || h < (stacked ? 100 : 80) ? " small" : ""}`}
          data-tone={t.key === selected ? 0 : Math.min(4, ++tone)} aria-pressed={t.key === selected}
          aria-label={`${t.label}: ${bytes(t.bytes)}, ${percent(t.bytes, total)}`} title={`${t.label} · ${bytes(t.bytes)}`}
          onClick={() => onSelect(t.key)} style={{ left: x, top: y, width: w, height: h }}>
          {w >= 46 && h >= 30 && (
            <span className="cell-label">
              <span className="cell-name"><Icon name={t.icon} size={20} /><span className="trunc">{t.label}</span></span>
              {h >= 54 && <span className="cell-size num">{bytes(t.bytes)}</span>}
              {!stacked && <span className="cell-pct num">{percent(t.bytes, total)}</span>}
            </span>
          )}
        </button>
      ))}
    </div>
  );
}

export function TileTable({ tiles, total, selected, onSelect, label }: Props) {
  return (
    <div className="table-wrap">
      <table className="table" aria-label={label}>
        <thead><tr><th>Nombre</th><th>Redundante</th><th>Copias</th><th>Del total</th></tr></thead>
        <tbody>
          {tiles.map((t) => (
            <tr key={t.key} className="clickable" aria-selected={t.key === selected} onClick={() => onSelect(t.key)}>
              <td className="name">
                <button className="row link-btn plain" aria-pressed={t.key === selected}><Icon name={t.icon} /><span className="path">{t.label}</span></button>
              </td>
              <td className="num">{bytes(t.bytes)}</td>
              <td className="num">{count(t.copies)}</td>
              <td className="num">{percent(t.bytes, total)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
