// All parts with their fields, as the table has them and the details of one or several.
import { byNumber, groups, listed } from "./parts.ts";
import type { Doc, Part } from "./types.ts";

export interface Row {
  ref: string;
  /** The symbols and footprints that an edit is made to, and the parts that they are: this one, and those with the same symbol. */
  ids: string[];
  refs: string[];
  /** Whether it is in the schematic, and on the board. */
  drawn: boolean;
  placed: boolean;
  fields: ReadonlyMap<string, string>;
}
/** The fields of symbols and footprints by their ids, as they are in the files. What is drawn has variables filled in. */
export type Written = ReadonlyMap<string, readonly (readonly [name: string, value: string])[]>;

/** What every part has, in this order. */
export const ALWAYS = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

/** One for each part, or only for those in `wanted`. */
export function rowsOf({ sheets, board }: { sheets: Doc[]; board: Doc | null }, written: Written, wanted?: ReadonlySet<string>): Row[] {
  const together = groups([...sheets, ...(board ? [board] : [])]), all = new Map<string, { drawn: Part[]; placed: Part[] }>();
  for (const doc of board ? [...sheets, board] : sheets)
    for (const p of doc.parts) {
      if (wanted && !wanted.has(p.ref)) continue;
      const one = all.get(p.ref) ?? { drawn: [], placed: [] };
      all.set(p.ref, one);
      one[doc === board ? "placed" : "drawn"].push(p);
    }
  return [...all].map(([ref, { drawn, placed }]) => {
    const fields = new Map([["Reference", ref]]);
    const put = (name: string, value: string | undefined) => void (value !== undefined && !name.startsWith("ki_") && !fields.get(name) && fields.set(name, value));
    for (const p of [...drawn, ...placed]) {
      for (const [name, value] of written.get(p.uuid ?? "") ?? [["Value", p.value], ...p.properties] as const) if (name !== "Footprint" || drawn.includes(p)) put(name, value);
      // That of the symbol is another thing than what is on the board.
      if (!drawn.length || p === drawn[0]) put("Footprint", p.footprint);
    }
    return { ref, ...together.get(ref)!, drawn: drawn.length > 0, placed: placed.length > 0, fields };
  });
}

export const valueOf = (row: Row, field: string): string => row.fields.get(field) ?? "";

/** The names of all fields: first what every part has, then the others as they come. */
export const columnsOf = (rows: readonly Row[]): string[] => [...new Set([...ALWAYS, ...rows.flatMap((r) => [...r.fields.keys()])])];

/** The value that all have, or null if they differ. */
export function common<T>(values: readonly T[]): T | null {
  return values.length && values.every((v) => v === values[0]) ? values[0]! : null;
}

/** Those in which every word is somewhere. */
export function filtered(rows: readonly Row[], words: string): Row[] {
  const wanted = words.toLowerCase().split(/\s+/).filter(Boolean);
  return rows.filter((r) => {
    const text = [...r.fields.values()].join("\n").toLowerCase();
    return wanted.every((w) => text.includes(w));
  });
}

/** In the order of one field, with those at the end that don't have it. */
export function sorted(rows: readonly Row[], field: string, down: boolean): Row[] {
  return [...rows].sort((a, b) => {
    const [x, y] = [valueOf(a, field), valueOf(b, field)];
    return Number(!x) - Number(!y) || (down ? -1 : 1) * byNumber(x, y) || byNumber(a.ref, b.ref);
  });
}

/** "MPN of R1 and R2", or "MPN of 12 Parts". */
export const nameOf = (field: string, refs: string[]) => `${field} of ${refs.length > 3 ? `${refs.length} Parts` : listed(refs)}`;
export const refsOf = (rows: readonly Row[]): string[] => [...new Set(rows.flatMap((r) => r.refs))].sort(byNumber);

/** What is wrong with a value, if there is something. `taken` has the references of all parts. */
export function wrong(field: string, value: string, rows: readonly Row[], taken: ReadonlySet<string>): string | undefined {
  if (field === "Footprint") return value && !/^[^:]+:[^:]+$/.test(value) ? "Type the library and the name, such as Resistor_SMD:R_0603_1608Metric" : undefined;
  if (field !== "Reference") return;
  if (rows.length !== 1) return "Each part has a reference of its own";
  if (value === rows[0]!.ref) return;
  if (!/^[^\d\s"][^\s"]*$/.test(value)) return "A reference starts with a letter and has no spaces, such as R12";
  if (rows[0]!.drawn && !/\d$/.test(value)) return "A reference ends with a number, such as R12";
  return taken.has(value) ? `${value} is taken` : undefined;
}

/** Why a field of these can't be changed here, if it can't. */
export function fixed(field: string, rows: readonly Row[]): string | undefined {
  if (field === "Reference" && rows.length > 1) return "Each part has a reference of its own";
  if (field === "Footprint" && !rows.every((r) => r.drawn)) return "What is only on the board gets another footprint in KiCad";
  return undefined;
}
