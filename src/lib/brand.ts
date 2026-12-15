// One vector geometry for the whole brand: every identity's logo, isotipo and app icon is the
// original monochrome SVG with only its fill and stroke colours remapped to the identity's slots.
import type { Identity } from "./identity.ts";

type Brand = Identity["brand"];

export const BRAND_FILES = [
  { name: "logo", source: "assets/brand/logo-mono.svg" },
  { name: "logo-fmf", source: "assets/brand/logo-fmf-mono.svg" },
  { name: "isotipo", source: "assets/brand/isotipo-mono.svg" },
  { name: "app-icon", source: "assets/brand/app-icon.svg" },
] as const;

// Isotipo parts are recognised by their geometry (path data), never by their position in the file.
const PARTS: [prefix: string, fill: keyof Brand, stroke: keyof Brand | null][] = [
  ["M31 26H70", "shadow", null],
  ["M12 9H55", "rear", "stroke"],
  ["M27 21H65", "front", "stroke"],
  ["M65 21V39", "fold", "stroke"],
  ["M40 43H65", "letter", null],
];
// Monochrome colours of the wordmark and the app-icon tile.
const WORD = "#181818";
const WORD_ACCENT = "#3B3B3B";
const TILE = "#F5F5F5";

export function colorize(svg: string, b: Brand): string {
  return svg.replace(/<(path|rect)\b[^>]*>/g, (original, kind: string) => {
    let tag = original;
    const set = (attr: "fill" | "stroke", value: string) => {
      tag = tag.replace(new RegExp(`${attr}="#[0-9A-Fa-f]{6}"`), `${attr}="${value}"`);
    };
    const fill = tag.match(/fill="(#[0-9A-Fa-f]{6})"/)?.[1]?.toUpperCase();
    const stroked = /stroke="#/.test(tag);
    if (kind === "rect") {
      // App icon: the tile (outlined) and its solid offset shadow.
      if (fill === TILE) set("fill", b.tile);
      else if (fill) set("fill", b.tileInk);
      if (stroked) set("stroke", b.tileInk);
      return tag;
    }
    const d = tag.match(/ d="([^"]*)"/)?.[1] ?? "";
    const part = PARTS.find(([prefix]) => d.startsWith(prefix));
    if (part) {
      set("fill", b[part[1]]);
      if (part[2] && stroked) set("stroke", b[part[2]]);
    } else if (fill === WORD) set("fill", b.word);
    else if (fill === WORD_ACCENT) set("fill", b.accent);
    else if (fill) throw new Error(`Unmapped brand colour ${fill}`);
    return tag;
  });
}

/** The SVG without its colours: equal before and after colorize, so geometry never changes. */
export function stripColors(svg: string): string {
  return svg.replace(/(fill|stroke)="#[0-9A-Fa-f]{6}"/g, '$1=""');
}
