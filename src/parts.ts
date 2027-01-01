// Which symbols and footprints change together.
import type { Doc } from "./types.ts";

/**
 * A part can be several symbols, one for each unit, and has a footprint. And a symbol on a sheet that is used twice is
 * two parts, which have everything in common but their references. `ids` are those of all symbols and footprints that
 * belong together, and `refs` the parts they are.
 */
export function together(docs: Doc[], ref: string): { refs: string[]; ids: string[] } {
  const all = docs.flatMap((d) => d.parts), refs = new Set([ref]), ids = new Set<string>();
  for (let before = 0; before !== refs.size; ) {
    before = refs.size;
    for (const p of all) if (p.uuid && refs.has(p.ref)) ids.add(p.uuid);
    for (const p of all) if (p.uuid && ids.has(p.uuid)) refs.add(p.ref);
  }
  return { refs: [...refs].sort(new Intl.Collator("en", { numeric: true }).compare), ids: [...ids] };
}

/** "R1", "R1 and R2" or "R1, R2 and R3". */
export const listed = (names: string[]) => [names.slice(0, -1).join(", "), names.at(-1)].filter(Boolean).join(" and ");
