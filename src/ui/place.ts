// Where things are, how wide they are and the side of the board, in the details, to type others.

import { groupOf } from "../kinds.ts";
import type { Pane } from "../pane.ts";
import { common } from "../table.ts";
import type { Piece } from "../types.ts";
import { amount, length, parseLength } from "../units.ts";
import { el } from "./dom.ts";
import { canChange, typed } from "./fields.ts";
import { measure } from "./grid.ts";

export interface Place {
  x?: number;
  y?: number;
  angle?: number;
  back?: boolean;
  width?: number;
}
let put: (pane: Pane, pieces: Piece[], to: Place) => void = () => {};
/** Who moves them there. */
export const onPlaceChange = (then: typeof put): void => void (put = then);

/** Farther than this, KiCad can't have it either. */
const FAR = 2000;
const WIDEST = 100;
const whole = (angle: number) => Number((((angle % 360) + 360) % 360).toFixed(4));
const isFree = (pieces: Piece[]) => canChange() && !pieces.some((p) => p.locked);

/** The places that they have in common. Of several on a sheet each would leave its wires. */
export function placeOf(pane: Pane, pieces: Piece[]): [string, HTMLElement][] {
  const { doc } = pane, { unit } = measure, can = isFree(pieces);
  if (!doc || !pieces.length) return [];
  const row = (name: string, shows: string | null, text: string | null, apply: (text: string) => string | void): [string, HTMLElement] => {
    const value = el("span", {}, shows ?? "Different");
    if (can) typed(value, name, text, apply);
    return [name, value];
  };
  const long = (name: string, all: number[], most: number, to: (v: number) => Place, least = -most) => {
    const mm = common(all);
    return row(name, mm === null ? null : length(mm, unit), mm === null ? null : amount(mm, unit), (text) => {
      const v = parseLength(text, unit);
      if (v === null) return "Type a length, such as 12.7, 500 mil or 0.5 in";
      if (v < least) return "It has to be wider than that";
      if (Math.abs(v) > most) return most === FAR ? "That is farther away than a drawing goes" : "That is wider than it can be";
      put(pane, pieces, to(v));
    });
  };
  const rows: [string, HTMLElement][] = [];
  if (pieces.every((p) => p.at) && (pieces.length === 1 || !doc.schematic)) {
    rows.push(long("X", pieces.map((p) => p.at![0]), FAR, (x) => ({ x })), long("Y", pieces.map((p) => p.at![1]), FAR, (y) => ({ y })));
  }
  if (pieces.every((p) => p.at && !["via", "junction", "no_connect", "sheet", "bus_entry", "image"].includes(p.kind))) {
    const angle = common(pieces.map((p) => whole(p.angle ?? 0)));
    rows.push(row("Angle", angle === null ? null : `${angle}°`, angle === null ? null : String(angle), (text) => {
      const to = Number(text.replace(",", ".").replace(/°\s*$/, ""));
      if (!text.trim() || !Number.isFinite(to)) return "Type an angle in degrees, such as 45";
      if (doc.schematic && to % 90) return "On a sheet it can be 0, 90, 180 or 270";
      put(pane, pieces, { angle: to });
    }));
  }
  if (pieces.every((p) => ["track", "shape"].includes(groupOf(p)) && p.items[0]!.width)) {
    const all = pieces.map((p) => p.items[0]!.width!), track = pieces.some((p) => p.items[0]!.track);
    rows.push(long("Width", all, WIDEST, (width) => ({ width }), track && !doc.schematic ? 0.001 : 0));
  }
  return rows;
}

/** The side of the board that footprints are on, to choose the other one. */
export function sideOf(pane: Pane, pieces: Piece[], backs: boolean[]): HTMLElement {
  const back = common(backs), name = (b: boolean) => (b ? "Back" : "Front");
  if (!isFree(pieces)) return el("span", {}, back === null ? "Different" : name(back));
  const choice = el("select", { "aria-label": "Side", class: "value" }, ...(back === null ? [el("option", { value: "", disabled: "", selected: "" }, "Different")] : []), ...[false, true].map((b) => el("option", { value: name(b), ...(b === back ? { selected: "" } : {}) }, name(b)))) as HTMLSelectElement;
  choice.addEventListener("change", () => {
    const to = choice.value === "Back";
    put(pane, pieces.filter((_, n) => backs[n] !== to), { back: to });
  });
  return choice;
}
