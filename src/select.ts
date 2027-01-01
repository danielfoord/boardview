// What is selected, as a list of things that the drawings have in common.
import type { Doc, Piece, Selected, Selection } from "./types.ts";

export const thing = (p: Piece): Selected => (p.ref ? { type: "ref", key: p.ref, id: p.id } : { type: "item", key: p.id });
export const same = (a: Selected, b: Selected) => a.type === b.type && a.key === b.key && a.id === b.id;
export const has = (all: Selection, s: Selected) => all.some((o) => same(o, s));
export const equal = (a: Selection, b: Selection) => a.length === b.length && a.every((s) => has(b, s));

export const added = (all: Selection, more: Selection): Selection => [...all, ...more.filter((s) => !has(all, s))];

/** Adds things, or takes them away if all of them are selected already. */
export function toggled(all: Selection, more: Selection): Selection {
  return more.every((s) => has(all, s)) ? all.filter((s) => !has(more, s)) : added(all, more);
}

/**
 * The pieces of a drawing that are selected. Nets are not among them: a net is a name that things have. A part that was
 * selected in the other drawing is every symbol or footprint of it here.
 */
export function piecesOf(doc: Doc, selection: Selection): Piece[] {
  const found = new Set<Piece>(), refs = new Set<string>();
  for (const { type, key, id } of selection) {
    const own = type === "net" ? undefined : doc.pieces.get(id ?? key);
    if (type === "item" ? own : own?.ref === key) found.add(own!);
    else if (type === "ref") refs.add(key);
  }
  if (refs.size) for (const p of doc.pieces.values()) if (p.ref && refs.has(p.ref)) found.add(p);
  return [...found];
}

/** Each thing with all others of its group. */
export function withGroups(doc: Doc, selection: Selection): Selection {
  const found = new Map<string, Piece>(), others: Selected[] = [];
  for (const s of selection) {
    const [piece] = s.type === "net" ? [] : piecesOf(doc, [s]);
    if (!piece) others.push(s);
    else for (const id of piece.group ?? [piece.id]) found.set(id, doc.pieces.get(id)!);
  }
  return [...[...found.values()].map(thing), ...others];
}
