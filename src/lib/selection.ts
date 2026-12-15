// Copies the user marks for removal. Nothing is ever marked beforehand, and at least one file
// of each group always stays out. The engine checks the same rule again before acting.

export interface GroupRef { id: number; files: number; size: number }
/** File id → its group and size. */
export type Selection = ReadonlyMap<number, { group: number; size: number }>;

export const EMPTY: Selection = new Map();

const chosenIn = (s: Selection, group: number) => [...s.values()].filter((v) => v.group === group).length;

/** True when `file` is the only one of its group that is not marked. */
export const isLast = (s: Selection, g: GroupRef, file: number): boolean => !s.has(file) && chosenIn(s, g.id) >= g.files - 1;

export function toggle(s: Selection, g: GroupRef, file: number): Selection {
  if (isLast(s, g, file)) return s;
  const next = new Map(s);
  if (!next.delete(file)) next.set(file, { group: g.id, size: g.size });
  return next;
}

export const dropGroup = (s: Selection, group: number): Selection => new Map([...s].filter(([, v]) => v.group !== group));

/** Replaces what was marked in the group: adding to it could mark every copy. */
export function selectOnly(s: Selection, g: GroupRef, files: number[]): Selection {
  return new Map([...dropGroup(s, g.id), ...files.map((f) => [f, { group: g.id, size: g.size }] as const)]);
}
