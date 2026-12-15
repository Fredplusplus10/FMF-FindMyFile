// Icons come only from the approved registry (assets/icon-registry.json + assets/icons).
// They are inlined so `currentColor` follows the surrounding text.
import registry from "../assets/icon-registry.json";

const files = import.meta.glob<string>("../assets/icons/*.svg", { query: "?raw", import: "default", eager: true });

export type IconName = keyof typeof registry;

const markup = new Map<string, string>(
  Object.entries(registry).map(([name, entry]) => {
    const raw = files[`../${entry.svg}`] ?? "";
    // Drop the file's fixed colour, size and title: the button or label next to it names it.
    const clean = raw
      .replace(/<title>.*?<\/title>/s, "")
      .replace(/<svg[^>]*>/, (tag) => tag.replace(/\s(color|role|width|height)="[^"]*"/g, ""));
    return [name, clean];
  }),
);

export function Icon({ name, size = 18 }: { name: IconName; size?: number }) {
  return (
    <span
      className="icon"
      aria-hidden="true"
      style={{ width: size, height: size }}
      dangerouslySetInnerHTML={{ __html: markup.get(name) ?? "" }}
    />
  );
}

/** Icon of one file: PDF has its own, the rest follow the category. */
export const fileIcon = (f: { name: string; category: string }): IconName =>
  (f.name.toLowerCase().endsWith(".pdf") ? "pdf" : CATEGORY_ICON[f.category] ?? "files");

export const CATEGORY_ICON: Record<string, IconName> = {
  image: "images", video: "videos", audio: "audio", document: "documents", spreadsheet: "sheet",
  presentation: "presentation", archive: "archive", installer: "files", code: "code", other: "files",
};
