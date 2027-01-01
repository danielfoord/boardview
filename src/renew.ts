// What the parts of a design have that their libraries don't, and the other way round. Rust compares them, in renew.rs.

import { byNumber, listed } from "./parts.ts";
import { outlines, reach } from "./outline.ts";
import type { Project } from "./project.ts";
import type { Doc } from "./types.ts";

/** Parts with the same difference. */
export interface Row {
  symbol: boolean;
  name: string;
  ids: string[];
  /** In sentences. None if they are as in the library. */
  changes: string[];
  /** What the design has changed of its own: fields, and where texts are or how they look. */
  fields: string[];
  looks: boolean;
  /** Why they can't be compared or updated. */
  problem: string | null;
}
/** One part, with all its symbols if it is in the schematic. */
export interface One {
  name: string;
  ids: string[];
}

/** The references of what is in the files, by their ids. A sheet that is used twice has two for one id. */
export function referencesOf({ sheets, board }: Pick<Project, "sheets" | "board">): Map<string, string[]> {
  const all = new Map<string, string[]>();
  for (const { uuid, ref } of [...sheets, ...(board ? [board] : [])].flatMap((d) => d.parts)) {
    if (!uuid) continue;
    const names = all.get(uuid) ?? [];
    if (!names.includes(ref)) all.set(uuid, [...names, ref].sort(byNumber));
  }
  return all;
}

/** The parts of a row. Symbols that share a reference are one: a part is updated whole. */
export function partsOf({ ids }: Pick<Row, "ids">, names: ReadonlyMap<string, string[]>): One[] {
  const all = new Map<string, One>();
  for (const id of ids) {
    const name = listed(names.get(id) ?? ["?"]), one = name === "?" ? undefined : all.get(name);
    if (one) one.ids.push(id);
    else all.set(name === "?" ? id : name, { name, ids: [id] });
  }
  return [...all.values()].sort((a, b) => byNumber(a.name, b.name));
}

/** What it is without its library. */
export const short = (name: string): string => name.slice(name.indexOf(":") + 1);
/** The references of those that are ticked, each once: a footprint and its symbol are one part. Supplies have none, and go by their name. */
export const chosen = (rows: readonly Row[], on: ReadonlySet<string>, names: ReadonlyMap<string, string[]>): string[] => [...new Set(rows.flatMap((r) => r.ids.filter((id) => on.has(id)).flatMap((id) => names.get(id) ?? [short(r.name)])))].sort(byNumber);

/** "R1, R2 and R3", or "14 parts". */
export const called = (names: readonly string[], most = 3): string => (names.length > most ? `${names.length} parts` : listed([...names]));
/** Where a row is used: "R1 and R2", or "4 times" for what has no reference. */
export function places(parts: readonly One[]): string {
  const names = parts.map((p) => p.name).filter((n) => n !== "?"), more = parts.length - names.length;
  return names.length ? called([...names, ...(more ? [`${more} more`] : [])], 6) : more === 1 ? "once" : `${more} times`;
}

/** What the library can have its way in, for those that are ticked. */
export function takable(rows: readonly Row[], on: ReadonlySet<string>): { fields: string[]; looks: boolean } {
  const some = rows.filter((r) => !r.problem && r.ids.some((id) => on.has(id)));
  return { fields: [...new Set(some.flatMap((r) => r.fields))].sort((a, b) => byNumber(a, b)), looks: some.some((r) => r.looks) };
}

/** Those that are ticked to begin with: what differs, of the parts that it is about. */
export const begins = (rows: readonly Row[], about: readonly string[] | null): Set<string> => new Set(rows.filter((r) => r.changes.length && !r.problem).flatMap((r) => r.ids.filter((id) => !about || about.includes(id))));

export type Side = "here" | "both" | "there";
/** One drawing out of three: what is the same, what only the design has, and what only the library has. */
export function over(same: Doc, here: Doc, there: Doc, side: Side): Doc {
  // Where both have copper the two colours mix.
  const tinted = (doc: Doc, ink: string) => doc.items.map((i) => ({ ...i, ink, ...(i.fill || i.w || i.shapes ? { dim: true } : {}) }));
  const items = [...tinted(same, "same"), ...(side === "there" ? [] : tinted(here, "onlyHere")), ...(side === "here" ? [] : tinted(there, "onlyThere"))];
  // The same place on the screen, whichever is shown.
  const [left, top, right, bottom] = reach([same, here, there].flatMap((d) => d.items.flatMap(outlines)));
  const box = right > left || bottom > top ? { x: (left + right) / 2, y: (top + bottom) / 2, w: Math.max(right - left, 1), h: Math.max(bottom - top, 1) } : same.box;
  return { ...same, items, page: null, alone: true, box };
}
