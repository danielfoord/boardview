// Lengths as people write them. Everywhere else they are in millimetres.
import type { Point } from "./types.ts";

const UNITS = { mm: 1, mil: 0.0254, in: 25.4 } as const;
export type Unit = keyof typeof UNITS;
const DIGITS: Record<Unit, number> = { mm: 3, mil: 1, in: 4 };

export const nextUnit = (unit: Unit): Unit => ({ mm: "mil", mil: "in", in: "mm" } as const)[unit];

/** Always with as many digits, so that it doesn't jump about while it changes. */
export const amount = (mm: number, unit: Unit) => (mm / UNITS[unit]).toFixed(DIGITS[unit]).replace(/^-(0\.?0*)$/, "$1");
export const length = (mm: number, unit: Unit) => `${amount(mm, unit)} ${unit}`;

/** A length that was typed, such as "1.27", "1,27", "50 mil" or "0.05in". Null if it isn't one. */
export function parseLength(text: string, unit: Unit): number | null {
  const m = /^\s*([-+]?(?:\d+(?:[.,]\d*)?|[.,]\d+))\s*(mm|mils?|in|")?\s*$/i.exec(text);
  if (!m) return null;
  const said = m[2]?.toLowerCase(), as = said === '"' ? "in" : said === "mils" ? "mil" : ((said ?? unit) as Unit);
  return Number(m[1]!.replace(",", ".")) * UNITS[as];
}

/** "1.270, 0.000 · 1.270 mm": how far along, how far down, and how far in all. */
export function between(from: Point, to: Point, unit: Unit): string {
  const [x, y] = [to[0] - from[0], to[1] - from[1]];
  return `${amount(x, unit)}, ${amount(y, unit)} · ${length(Math.hypot(x, y), unit)}`;
}
