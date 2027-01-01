// Where a thing is, in the details, to type another place.

import type { Pane } from "../pane.ts";
import type { Piece } from "../types.ts";
import { amount, length, parseLength } from "../units.ts";
import { el } from "./dom.ts";
import { typed } from "./fields.ts";
import { measure } from "./grid.ts";
import { page, shown } from "./shown.ts";

let put: (pane: Pane, piece: Piece, to: { x?: number; y?: number; angle?: number }) => void = () => {};
/** Who moves it there. */
export const onPlaceChange = (then: typeof put): void => void (put = then);

/** Farther than this, KiCad can't have it either. */
const FAR = 2000;

export function placeOf(pane: Pane, piece: Piece): [string, HTMLElement][] {
  if (!piece.at || !pane.doc) return [];
  const can = page.canEdit && !shown.mine && !piece.locked, { unit } = measure;
  const row = (name: string, shows: string, written: string, apply: (text: string) => string | void): [string, HTMLElement] => {
    const value = el("span", {}, shows);
    if (can) typed(value, name, written, apply);
    return [name, value];
  };
  const along = (name: string, n: 0 | 1) =>
    row(name, length(piece.at![n], unit), amount(piece.at![n], unit), (text) => {
      const to = parseLength(text, unit);
      if (to === null) return "Type a length, such as 12.7, 500 mil or 0.5 in";
      if (Math.abs(to) > FAR) return "That is farther away than a drawing goes";
      put(pane, piece, n ? { y: to } : { x: to });
    });
  const turned = ((piece.angle ?? 0) % 360 + 360) % 360, has = !pane.doc.schematic && piece.angle !== undefined && piece.kind !== "via";
  return [
    along("X", 0),
    along("Y", 1),
    ...(has
      ? [row("Angle", `${turned}°`, String(turned), (text) => {
          const to = Number(text.replace(",", ".").replace(/°\s*$/, ""));
          if (!text.trim() || !Number.isFinite(to)) return "Type an angle in degrees, such as 45";
          put(pane, piece, { angle: to });
        })]
      : []),
  ];
}
