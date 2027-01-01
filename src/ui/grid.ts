// The grid and the units that are in use, and where the pointer is.

import { type Grid, type Kind, inMillimetres, SIZES, USUAL } from "../grid.ts";
import type { Doc, Point } from "../types.ts";
import { amount, between, length, type Unit } from "../units.ts";
import { $ } from "./dom.ts";

const named = (kind: Kind) => SIZES[kind].map((s) => s.join(" "));
/** Kept by its name: the list can change. */
const kept = (kind: Kind) => {
  const n = named(kind).indexOf(localStorage.getItem(`grid-${kind}`) ?? "");
  return n < 0 ? USUAL[kind] : n;
};
const unit = localStorage.getItem("unit");

export const measure = {
  /** Which of `SIZES`. */
  size: { board: kept("board"), schematic: kept("schematic") },
  shows: localStorage.getItem("grid") !== "off",
  unit: (unit === "mil" || unit === "in" ? unit : "mm") as Unit,
};
export function keep(): void {
  for (const kind of ["board", "schematic"] as const) localStorage.setItem(`grid-${kind}`, named(kind)[measure.size[kind]]!);
  localStorage.setItem("grid", measure.shows ? "on" : "off");
  localStorage.setItem("unit", measure.unit);
}

export function gridOf(doc: Doc): Grid {
  const kind = doc.schematic ? "schematic" : "board";
  return { size: inMillimetres(SIZES[kind][measure.size[kind]]!), origin: doc.grid ?? [0, 0] };
}

let last: { at: Point; from: Point | null } | null = null;
/** Says where the pointer is, and how far from where something began. */
export function showPoint(at: Point | null, from: Point | null = null): void {
  last = at && { at, from };
  $("#point").textContent = at ? `${amount(at[0], measure.unit)}, ${length(at[1], measure.unit)}` : "";
  $("#far").textContent = at && from ? between(from, at, measure.unit) : "";
}
export const showPointAgain = () => showPoint(last?.at ?? null, last?.from ?? null);
