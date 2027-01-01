// Which symbols and footprints change together.
import type { Doc, Selection } from "./types.ts";

/** `ids` are those of all symbols and footprints that belong together, and `refs` the parts they are. */
export interface Together {
  refs: string[];
  ids: string[];
}
export const byNumber = new Intl.Collator("en", { numeric: true }).compare;

/**
 * For each part, by its reference. A part can be several symbols, one for each unit, and has a footprint. And a symbol on
 * a sheet that is used twice is two parts, which have everything in common but their references.
 */
export function groups(docs: Doc[]): Map<string, Together> {
  const ids = new Map<string, Set<string>>(), refs = new Map<string, Set<string>>();
  const put = (to: Map<string, Set<string>>, key: string, one: string) => void (to.get(key) ?? to.set(key, new Set()).get(key)!).add(one);
  for (const p of docs.flatMap((d) => d.parts)) {
    if (!ids.has(p.ref)) ids.set(p.ref, new Set());
    if (p.uuid) put(ids, p.ref, p.uuid), put(refs, p.uuid, p.ref);
  }
  const all = new Map<string, Together>();
  for (const ref of ids.keys()) {
    if (all.has(ref)) continue;
    // They grow while this goes through them.
    const mine = new Set([ref]), own = new Set<string>();
    for (const r of mine) for (const id of ids.get(r)!) if (!own.has(id)) for (const other of (own.add(id), refs.get(id)!)) mine.add(other);
    const one = { refs: [...mine].sort(byNumber), ids: [...own] };
    for (const r of mine) all.set(r, one);
  }
  return all;
}

/** "R1", "R1 and R2" or "R1, R2 and R3". */
export const listed = (names: string[]) => [names.slice(0, -1).join(", "), names.at(-1)].filter(Boolean).join(" and ");

/** What is selected, after an edit that gave parts other references. `before` and `after` are all drawings. */
export function renamed(before: Doc[], after: Doc[], selection: Selection): Selection {
  const there = new Set(after.flatMap((d) => d.parts.map((p) => p.ref)));
  return selection.map((s) => {
    if (s.type !== "ref" || there.has(s.key)) return s;
    for (const doc of before) {
      const was = doc.parts.find((p) => p.ref === s.key && p.uuid), now = was && after.find((d) => d.path === doc.path)?.parts.find((p) => p.uuid === was.uuid);
      if (now) return { ...s, key: now.ref };
    }
    return s;
  });
}
