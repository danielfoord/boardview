// The sheets of a project in their order: which ones are beside each other, and where one is put.
import type { Doc } from "./types.ts";

type Sheet = Pick<Doc, "path" | "file">;
const above = ({ path }: Pick<Doc, "path">) => path.slice(0, path.lastIndexOf("/"));

/** Those on the same sheet, or on none, in their order. */
export const beside = <S extends Sheet>(all: readonly S[], s: S): S[] => all.filter((o) => above(o) === above(s));
export const usesOf = (all: readonly Sheet[], s: Sheet): number => all.filter((o) => o.file === s.file).length;

export interface Place {
  top: number;
  bottom: number;
}
/** Before which of them something is put that is let go at `y`. One more than there are is the end. */
export function placeAt(places: readonly Place[], y: number): number {
  const at = places.findIndex((p) => y < (p.top + p.bottom) / 2);
  return at < 0 ? places.length : at;
}

/** What a field of a title block is called in the file. */
export const TITLE: readonly (readonly [field: string, name: string])[] = [["title", "Title"], ["date", "Date"], ["rev", "Revision"], ["company", "Company"], ...Array.from({ length: 9 }, (_, n) => [String(n + 1), `Comment ${n + 1}`] as const)];
export interface Paper {
  name: string;
  portrait: boolean;
  /** Of one of its own, in millimetres. */
  size: [number, number] | null;
}
export const PAPERS: readonly (readonly [name: string, about: string])[] = [
  ["A5", "210 × 148 mm"], ["A4", "297 × 210 mm"], ["A3", "420 × 297 mm"], ["A2", "594 × 420 mm"], ["A1", "841 × 594 mm"], ["A0", "1189 × 841 mm"],
  ["USLetter", "11 × 8.5 in"], ["USLegal", "14 × 8.5 in"], ["USLedger", "17 × 11 in"],
  ["A", "11 × 8.5 in"], ["B", "17 × 11 in"], ["C", "22 × 17 in"], ["D", "34 × 22 in"], ["E", "44 × 34 in"], ["GERBER", "32 × 32 in"],
];

/** What is asked of Rust: for one file what has changed, and for the others what is to be on all of them. */
export interface PageChange {
  file: string;
  paper: Paper | null;
  title: [field: string, text: string][];
}
export function pageChanges(file: string, others: readonly string[], before: { paper: Paper; title: Record<string, string> }, now: { paper: Paper; title: Record<string, string> }, everywhere: ReadonlySet<string>): PageChange[] {
  const same = (a: Paper, b: Paper) => JSON.stringify([a.name, a.portrait, a.size]) === JSON.stringify([b.name, b.portrait, b.size]);
  const own = Object.entries(now.title).filter(([f, text]) => text !== (before.title[f] ?? ""));
  const all: PageChange[] = [];
  if (own.length || !same(before.paper, now.paper)) all.push({ file, paper: same(before.paper, now.paper) ? null : now.paper, title: own });
  if (everywhere.size) for (const other of others) all.push({ file: other, paper: everywhere.has("paper") ? now.paper : null, title: Object.entries(now.title).filter(([f]) => everywhere.has(f)) });
  return all;
}
