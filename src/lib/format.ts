// Number formats shared by every screen (Spanish locale, binary units like the engine).

const one = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const int = new Intl.NumberFormat("es-ES");
const UNITS = ["B", "KB", "MB", "GB", "TB"];

export function bytes(n: number): string {
  let v = n;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  if (i === 0) return `${int.format(n)} B`;
  return `${v >= 100 ? int.format(Math.round(v)) : one.format(v)} ${UNITS[i]}`;
}

export const count = (n: number): string => int.format(n);

/** A quantity and its noun in agreement. The default plural adds an "s". */
export const plural = (n: number, one: string, many = `${one}s`): string => `${count(n)} ${n === 1 ? one : many}`;

export function percent(part: number, whole: number): string {
  if (whole <= 0) return "0 %";
  const p = (part / whole) * 100;
  return `${p > 0 && p < 1 ? "<1" : int.format(Math.round(p))} %`;
}

const dateFmt = new Intl.DateTimeFormat("es-ES", { day: "numeric", month: "short", year: "numeric" });
const timeFmt = new Intl.DateTimeFormat("es-ES", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
const clockFmt = new Intl.DateTimeFormat("es-ES", { hour: "2-digit", minute: "2-digit" });

export const date = (secs: number): string => dateFmt.format(secs * 1000);
export const dateTime = (secs: number): string => timeFmt.format(secs * 1000);
export const clock = (secs: number): string => clockFmt.format(secs * 1000);

/** Parent folder of a displayed path, for compact "Ubicación" columns. */
export function folderOf(display: string): string {
  const i = Math.max(display.lastIndexOf("\\"), display.lastIndexOf("/"));
  return i > 0 ? display.slice(0, i) : display;
}
