// What is in a bus and where each of its nets goes, what to take out of it, and names for groups of nets.
import { type Named, order, plain } from "./labels.ts";
import type { Some } from "./placing.ts";
import { whereOf } from "./renaming.ts";
import type { Doc, Point, Selection } from "./types.ts";

/** A net in a bus, as the library says it. */
export interface Goes {
  name: string;
  pins: [ref: string, number: string][];
  /** It has a label by itself on the sheet of the bus. */
  is_out: boolean;
}
export interface Inside {
  /** Its labels and the pins of sheets, the one that it is called after first. */
  said: Named[];
  members: Goes[];
}
export interface Group {
  name: string;
  members: string[];
}

/** Whether a text can only be the name of a bus, or looks like one. The library knows. */
export const looksLikeBus = (text: string): boolean => /\[\d+\.\.\d+\]/.test(text) || /(^|[^~_^$])\{(?!slash\})/.test(text);

/** The bus that is selected, by a piece of it, a label on it or its name. Null if it is something else. */
export function busOf(doc: Doc | null, selection: Selection): { sheet: string; id: string } | null {
  const where = whereOf(doc, selection), piece = where && doc?.pieces.get(where.id);
  if (!where || !piece) return null;
  return piece.kind === "bus" || (/label$/.test(piece.kind) && looksLikeBus(piece.items.find((i) => i.str)?.str ?? "")) ? { sheet: where.sheet, id: where.id } : null;
}

/** The parts that a net goes to, each with its pins: "3, 4". */
export function partsOf({ pins }: Goes): [ref: string, numbers: string][] {
  const parts = new Map<string, string[]>();
  for (const [ref, number] of pins) parts.set(ref, [...(parts.get(ref) ?? []), number]);
  return [...parts].sort(([a], [b]) => order(a, b)).map(([ref, all]) => [ref, all.sort(order).join(", ")]);
}
/** In one line: "J1 3, U2 4, 5". */
export const placesOf = (goes: Goes): string => partsOf(goes).map((p) => p.join(" ")).join(", ");

/** "8 nets, D0 to D7", or all of them if they are few. */
export function counted(names: readonly string[]): string {
  const all = names.map(plain), [first] = all, last = all.at(-1);
  const which = all.length < 2 ? (first ?? "") : all.length < 4 ? `${all.slice(0, -1).join(", ")} and ${last}` : `${first} to ${last}`;
  return `${all.length} ${all.length === 1 ? "net" : "nets"}, ${which}`;
}

/** What is likely to be wanted: those that aren't out yet on this sheet. */
export const left = ({ members }: Inside): string[] => members.filter((m) => !m.is_out).map((m) => m.name);

const CORNER: Point = [0, 0];
/** What hangs on the pointer: `text` has the entries, wires and labels. It is held where the first entry is on the bus. */
export const bundle = (text: string, names: readonly string[]): Some => ({ text, name: counted(names), faces: "across", grip: CORNER });

/** What was typed for groups: a name, and the nets in it with spaces or commas between them. Rows without anything are none. */
export const groupsFrom = (rows: readonly (readonly [name: string, members: string])[]): Group[] =>
  rows.map(([name, members]) => ({ name: name.trim(), members: members.split(/[\s,]+/).filter(Boolean) })).filter((g) => g.name || g.members.length);
