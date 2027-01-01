// Parts that are drawn in several units, and those of them that aren't on a sheet yet.
import { byNumber } from "./parts.ts";
import { letterOf } from "./symbol.ts";
import type { Doc, Part } from "./types.ts";

export interface Unit {
  ref: string;
  unit: number;
  /** What the symbol calls it, such as "Supply". */
  name: string;
  /** Of how many it is one. */
  of: number;
  /** The symbol with its library, such as `lamp:BUF2`. */
  symbol: string;
  footprint: string;
}

/** "U1B". */
export const nameOf = ({ ref, unit }: Pick<Unit, "ref" | "unit">): string => ref + letterOf(unit);
/** "R1", or "U1B" of one that has several units. */
export const partName = ({ ref, unit, units }: Part): string => (units && units.length > 1 ? nameOf({ ref, unit: unit! }) : ref);

/** Those of all parts on the sheets of a project, in their order. A part without a number could be any. */
export function unplaced(sheets: readonly Doc[]): Unit[] {
  const parts = new Map<string, { part: Part; there: Set<number> }>();
  for (const part of sheets.flatMap((d) => d.parts)) {
    if (!part.units || part.units.length < 2 || !/\d$/.test(part.ref)) continue;
    const known = parts.get(part.ref);
    // Two that are something else can have the same reference by mistake.
    if (known && known.part.symbol === part.symbol) known.there.add(part.unit!);
    else if (!known) parts.set(part.ref, { part, there: new Set([part.unit!]) });
  }
  return [...parts.values()]
    .sort((a, b) => byNumber(a.part.ref, b.part.ref))
    .flatMap(({ part: { ref, units, symbol, footprint }, there }) => units!.filter(([unit]) => !there.has(unit)).map(([unit, name]) => ({ ref, unit, name, of: units!.length, symbol: symbol ?? "", footprint: footprint ?? "" })));
}

/** The one that is offered when a symbol is placed: of the part that the last one belongs to, or else of the first one. */
export function offered(all: readonly Unit[], symbol: string, last?: string): Unit | null {
  const fit = all.filter((u) => u.symbol === symbol);
  return fit.find((u) => u.ref === last) ?? fit[0] ?? null;
}
