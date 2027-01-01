// What is where in a drawing. After an edit only what it touched is put in its place again.
import { Near } from "./near.ts";
import type { Box4 } from "./outline.ts";
import type { Doc, Piece } from "./types.ts";

interface Known<T> {
  doc: Doc;
  near: Near<T>;
  of: Map<Piece, [Box4, T][]>;
  /** The places of the pieces in the file. */
  order: Map<Piece, number>;
}

/** The pieces that are only in the first of two drawings, and those that are only in the second. */
export function difference(before: Doc, after: Doc): { gone: Piece[]; added: Piece[] } {
  const not = (one: Doc, other: Doc) => [...one.pieces.values()].filter((p) => other.pieces.get(p.id) !== p);
  return before === after ? { gone: [], added: [] } : { gone: not(before, after), added: not(after, before) };
}

/** Finds the things of a drawing, of which each piece has some. */
export class Where<T> {
  private known = new WeakMap<object, Known<T>>();
  private things: (p: Piece, doc: Doc) => Iterable<[Box4, T]>;

  constructor(things: (p: Piece, doc: Doc) => Iterable<[Box4, T]>) {
    this.things = things;
  }

  /** What is near in this drawing, and the places of its pieces in the file. */
  in(doc: Doc): { near: Near<T>; order: Map<Piece, number> } {
    const line = doc.origin ?? doc, before = this.known.get(line);
    if (before?.doc === doc) return before;
    const { near, of } = before ?? { near: new Near<T>(), of: new Map<Piece, [Box4, T][]>() };
    const { gone, added } = before ? difference(before.doc, doc) : { gone: [], added: doc.pieces.values() };
    for (const p of gone) {
      for (const [box, what] of of.get(p) ?? []) near.remove(box, what);
      of.delete(p);
    }
    for (const p of added) {
      const all = [...this.things(p, doc)];
      of.set(p, all);
      for (const [box, what] of all) near.add(box, what);
    }
    const now = { doc, near, of, order: new Map([...doc.pieces.values()].map((p, n) => [p, n])) };
    this.known.set(line, now);
    return now;
  }
}
