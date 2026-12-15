// Squarified treemap (Bruls, Huizing, van Wijk 2000). Areas stay proportional to
// the values: the map is a reading of real data, never decoration.

export interface Cell<T> {
  item: T;
  x: number;
  y: number;
  w: number;
  h: number;
}

export function squarify<T>(items: readonly T[], value: (t: T) => number, w: number, h: number): Cell<T>[] {
  const list = items.filter((t) => value(t) > 0).sort((a, b) => value(b) - value(a));
  const total = list.reduce((s, t) => s + value(t), 0);
  const out: Cell<T>[] = [];
  if (total <= 0 || w <= 0 || h <= 0) return out;
  const area = list.map((t) => (value(t) * w * h) / total);
  const rect = { x: 0, y: 0, w, h };

  const worst = (row: number[], side: number): number => {
    const s = row.reduce((acc, i) => acc + area[i]!, 0);
    const max = Math.max(...row.map((i) => area[i]!));
    const min = Math.min(...row.map((i) => area[i]!));
    return Math.max((side * side * max) / (s * s), (s * s) / (side * side * min));
  };

  const place = (row: number[]): void => {
    const s = row.reduce((acc, i) => acc + area[i]!, 0);
    if (rect.w >= rect.h) {
      const cw = s / rect.h;
      let y = rect.y;
      for (const i of row) {
        const ch = area[i]! / cw;
        out.push({ item: list[i]!, x: rect.x, y, w: cw, h: ch });
        y += ch;
      }
      rect.x += cw;
      rect.w -= cw;
    } else {
      const rh = s / rect.w;
      let x = rect.x;
      for (const i of row) {
        const cw = area[i]! / rh;
        out.push({ item: list[i]!, x, y: rect.y, w: cw, h: rh });
        x += cw;
      }
      rect.y += rh;
      rect.h -= rh;
    }
  };

  let row: number[] = [];
  for (let i = 0; i < list.length; ) {
    const side = Math.min(rect.w, rect.h);
    const next = [...row, i];
    if (row.length === 0 || worst(next, side) <= worst(row, side)) {
      row = next;
      i++;
    } else {
      place(row);
      row = [];
    }
  }
  if (row.length) place(row);
  return out;
}
