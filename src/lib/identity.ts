// Chromatic identities: one declarative JSON file per identity in src/identities/.
// An identity is valid only if every colour comes from its own palette (paletteIssues)
// and every text, control and indicator pair meets WCAG AA (contrastIssues).
import monochrome from "../identities/monochrome.json" with { type: "json" };
import command from "../identities/command.json" with { type: "json" };
import limeCarbon from "../identities/lime-carbon.json" with { type: "json" };
import cereza from "../identities/cereza-mantequilla.json" with { type: "json" };
import coral from "../identities/coral-arena.json" with { type: "json" };
import spotlight from "../identities/spotlight.json" with { type: "json" };
import sentinel from "../identities/sentinel.json" with { type: "json" };
import terminal from "../identities/terminal.json" with { type: "json" };
import blacklight from "../identities/blacklight.json" with { type: "json" };
import titanium from "../identities/titanium.json" with { type: "json" };

export const TOKEN_KEYS = [
  "background", "surface", "surface-raised", "surface-alt", "surface-muted", "surface-selected", "surface-hover",
  "text-primary", "text-secondary", "text-on-primary", "text-on-selection",
  "border", "divider", "outline", "outline-hover", "shadow", "shadow-strong", "shadow-overlay",
  "primary", "primary-hover", "primary-pressed", "secondary", "accent", "focus", "selection",
  "chart-series-1", "chart-series-2", "chart-series-3", "chart-series-4", "chart-background", "chart-hover",
] as const;
export type TokenKey = (typeof TOKEN_KEYS)[number];

/** Colour slots of the logo, isotipo and app icon (one geometry, see brand.ts). */
export const BRAND_KEYS = ["shadow", "stroke", "rear", "front", "fold", "letter", "word", "accent", "tile", "tileInk"] as const;
export type BrandKey = (typeof BRAND_KEYS)[number];

export interface Identity {
  id: string;
  name: string;
  description: string;
  scheme: "light" | "dark";
  /** The identity's palette; `origin` lists colours taken from its original brand assets. */
  swatches: { primary: string; secondary: string; complementary: string; origin?: string[] };
  tokens: Record<TokenKey, string>;
  brand: Record<BrandKey, string>;
}

export const DEFAULT_IDENTITY = "monochrome";

const HEX = /^#[0-9a-fA-F]{6}$/;
const ID = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;

// --- Colour maths (sRGB, WCAG 2 luminance, OKLCH) -------------------------------------------

const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
const linear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);

function luminance(hex: string): number {
  const [r = 0, g = 0, b = 0] = channels(hex).map(linear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio between two colours (1 to 21). */
export function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

/** OKLCH lightness, chroma and hue (degrees) of an sRGB colour. */
export function oklch(hex: string): { l: number; c: number; h: number } {
  const [r = 0, g = 0, b = 0] = channels(hex).map(linear);
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  return { l: L, c: Math.hypot(A, B), h: ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360 };
}

// --- Rules -----------------------------------------------------------------------------------

const TEXT_SURFACES: TokenKey[] = [
  "background", "surface", "surface-raised", "surface-alt", "surface-muted", "surface-selected", "surface-hover", "secondary",
  "chart-series-1", "chart-series-2", "chart-series-3", "chart-series-4", "chart-background", "chart-hover",
];
const PAIRS: [TokenKey, TokenKey[], number][] = [
  ["text-primary", TEXT_SURFACES, 4.5],
  ["text-secondary", ["background", "surface", "surface-raised", "surface-alt", "surface-muted", "surface-selected", "surface-hover"], 4.5],
  ["text-on-primary", ["primary", "primary-hover", "primary-pressed"], 4.5],
  ["text-on-selection", ["selection"], 4.5],
  // The line also outlines every `selection` fill, so a light selection stays visible.
  ["border", ["background", "surface", "surface-muted", "chart-background"], 3],
  ["accent", ["background", "surface"], 3],
  ["focus", ["background", "surface", "surface-raised", "surface-selected", "surface-muted"], 3],
];

/** Text (4.5:1) and control/indicator (3:1) pairs that fail WCAG AA. */
export function contrastIssues(identity: Identity): string[] {
  const t = identity.tokens;
  return PAIRS.flatMap(([fg, bgs, min]) =>
    bgs.filter((bg) => contrast(t[fg], t[bg]) < min).map((bg) => `${fg} on ${bg}: ${contrast(t[fg], t[bg]).toFixed(2)} < ${min}`),
  );
}

/**
 * Colours that do not belong to the identity's own palette. A colour belongs when it is a tint,
 * shade or tone of one of its anchors: its OKLCH chroma off that anchor's hue is at most 0.012.
 * Plain greys are accepted only in identities that have a neutral anchor; white and black always.
 */
export function paletteIssues(identity: Identity): string[] {
  const anchors = [identity.swatches.primary, identity.swatches.secondary, identity.swatches.complementary, ...(identity.swatches.origin ?? [])].map(oklch);
  const neutralAnchor = anchors.some((a) => a.c < 0.012);
  const belongs = (hex: string) => {
    const x = oklch(hex);
    if (x.l >= 0.985 || x.l <= 0.08) return true;
    if (x.c < 0.004) return neutralAnchor;
    return anchors.some((a) => {
      if (a.c < 0.004) return false;
      const d = ((x.h - a.h) * Math.PI) / 180;
      return Math.cos(d) > 0 && Math.abs(x.c * Math.sin(d)) <= 0.012;
    });
  };
  const all: [string, string][] = [
    ...TOKEN_KEYS.map((k): [string, string] => [k, identity.tokens[k]]),
    ...BRAND_KEYS.map((k): [string, string] => [`brand.${k}`, identity.brand[k]]),
  ];
  return all.filter(([, hex]) => !belongs(hex)).map(([k, hex]) => `${k} ${hex} is outside the palette`);
}

/** Structural checks, then palette membership. An empty list means the identity can be used. */
export function validateIdentity(raw: unknown): string[] {
  if (!raw || typeof raw !== "object") return ["not an object"];
  const r = raw as Record<string, unknown>;
  const errors: string[] = [];
  if (typeof r.id !== "string" || !ID.test(r.id) || r.id.length > 32) errors.push("id");
  if (typeof r.name !== "string" || !r.name.trim() || r.name.length > 40) errors.push("name");
  if (typeof r.description !== "string" || r.description.length > 200) errors.push("description");
  if (r.scheme !== "light" && r.scheme !== "dark") errors.push("scheme");
  const group = (name: string, keys: readonly string[]) => {
    const g = r[name] as Record<string, unknown> | undefined;
    if (!g || typeof g !== "object") return errors.push(name);
    for (const k of keys) if (typeof g[k] !== "string" || !HEX.test(g[k] as string)) errors.push(`${name}.${k}`);
  };
  group("swatches", ["primary", "secondary", "complementary"]);
  const origin = (r.swatches as Record<string, unknown> | undefined)?.origin;
  if (origin !== undefined && (!Array.isArray(origin) || !origin.every((x) => typeof x === "string" && HEX.test(x)))) errors.push("swatches.origin");
  group("tokens", TOKEN_KEYS);
  group("brand", BRAND_KEYS);
  return errors.length ? errors : paletteIssues(r as unknown as Identity);
}

// Invalid files are skipped rather than breaking the app; the tests require all of them to pass.
export const IDENTITIES: Identity[] = [monochrome, command, limeCarbon, cereza, coral, spotlight, sentinel, terminal, blacklight, titanium]
  .filter((i) => validateIdentity(i).length === 0) as Identity[];

export function findIdentity(id: string | undefined): Identity {
  return IDENTITIES.find((i) => i.id === id) ?? (IDENTITIES[0] as Identity);
}

/** The CSS variables of an identity, for the whole document or for one preview card. */
export function identityVars(identity: Identity): Record<string, string> {
  return Object.fromEntries(TOKEN_KEYS.map((k) => [`--${k}`, identity.tokens[k]]));
}

/** Applies an identity to the document: every token becomes a CSS variable. Nothing else changes. */
export function applyIdentity(identity: Identity, el: HTMLElement = document.documentElement): void {
  // One frame without transitions so the whole interface changes at once.
  el.classList.add("identity-switch");
  for (const [name, value] of Object.entries(identityVars(identity))) el.style.setProperty(name, value);
  el.style.colorScheme = identity.scheme;
  el.dataset.identity = identity.id;
  requestAnimationFrame(() => requestAnimationFrame(() => el.classList.remove("identity-switch")));
}
