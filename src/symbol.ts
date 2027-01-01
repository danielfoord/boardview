// A symbol in its editor, as symbol.rs has it, and what the page needs to know about pins.
import type { Point } from "./types.ts";
import { moved, neat, type Shape } from "./shapes.ts";

export interface Other {
  name: string;
  does: string;
  shape: string;
}
/** A pin, a field or something drawn. */
export interface Thing extends Shape {
  /** 0 is for all units, and for all ways to draw it. */
  unit: number;
  style: number;
  width: number;
  dash: string;
  name: string;
  number: string;
  does: string;
  shape: string;
  others: Other[];
  numberSize: number;
  bold: boolean;
  italic: boolean;
  hidden: boolean;
  named: boolean;
  /** As it was read. Nothing for a new one. */
  text: string;
}
export interface Draft {
  name: string;
  like: string | null;
  power: string;
  demorgan: boolean;
  styles: string[];
  numbersHidden: boolean;
  namesHidden: boolean;
  namesOffset: number;
  excludeFromSim: boolean | null;
  inBom: boolean | null;
  onBoard: boolean | null;
  inPosFiles: boolean | null;
  jumpers: boolean | null;
  fields: Thing[];
  units: { unit: number; style: number; name: string }[];
  items: Thing[];
  first: string[];
  last: string[];
  text: string;
}
/** A row of a table of pins, as pins.rs has it. */
export interface PinRow {
  number: string;
  name: string;
  does: string;
  shape: string;
  side: string;
  unit: number;
  others: string[];
}

/** KiCad's words for what a pin does, and what they are called here. */
export const DOES: readonly [string, string][] = [
  ["input", "Input"], ["output", "Output"], ["bidirectional", "Input and output"], ["tri_state", "Tri-state"], ["passive", "Passive"], ["power_in", "Supply, in"], ["power_out", "Supply, out"],
  ["open_collector", "Open collector"], ["open_emitter", "Open emitter"], ["no_connect", "Not connected"], ["free", "Free"], ["unspecified", "Not said"],
];
export const SHAPES: readonly [string, string][] = [
  ["line", "Line"], ["inverted", "Inverted"], ["clock", "Clock"], ["inverted_clock", "Inverted clock"], ["input_low", "Input, low"], ["clock_low", "Clock, low"], ["output_low", "Output, low"], ["edge_clock_high", "Falling edge"], ["non_logic", "Not logic"],
];
export const SIDES = ["left", "right", "top", "bottom"] as const;
export type Side = (typeof SIDES)[number];

export const sideOf = (angle: number): Side => (({ 0: "left", 90: "bottom", 180: "right", 270: "top" }) as const)[(((Math.round(angle / 90) * 90) % 360) + 360) % 360] ?? "left";
const ANGLE: Record<Side, number> = { left: 0, bottom: 90, right: 180, top: 270 };

const NOTHING: Thing = {
  kind: "", unit: 1, style: 1, points: [], angle: 0, radius: 0, width: 0, dash: "", fill: "", name: "", number: "", said: "", does: "", shape: "", others: [], length: 0,
  size: 1.27, numberSize: 1.27, bold: false, italic: false, justify: "", hidden: false, named: false, text: "",
};
/** A new one of its kind. */
export function made(kind: string, points: Point[], more: Partial<Thing> = {}): Thing {
  const drawn = /^(rectangle|polyline|circle|arc|bezier|text_box)$/.test(kind) && { dash: "default", fill: "none", width: kind === "text_box" ? 0 : 0.254 };
  return { ...NOTHING, kind, points, ...drawn, ...(kind === "pin" && { does: "unspecified", shape: "line", length: 2.54 }), ...more };
}

/** The number after the highest one. */
export function nextNumber(pins: readonly Thing[]): string {
  const all = pins.map((p) => /^([A-Za-z]*)(\d+)$/.exec(p.number)).filter((m) => m !== null);
  const last = all.at(-1);
  if (!last) return pins.length ? "" : "1";
  const start = last[1]!;
  return start + (Math.max(...all.filter((m) => m[1] === start).map((m) => Number(m[2]))) + 1);
}
/** A pin like the one before it. */
export function nextPin(pins: readonly Thing[], at: Point, unit: number, style: number): Thing {
  const last = pins.at(-1);
  return made("pin", [at], { unit, style, number: nextNumber(pins), ...(last && { angle: last.angle, length: last.length, size: last.size, numberSize: last.numberSize, does: last.does }) });
}

/** A pin at the end of another side of the body. */
export function toSide(pin: Thing, side: Side, others: readonly Thing[]): Thing {
  const near = (t: Thing) => t !== pin && (t.unit === pin.unit || !t.unit || !pin.unit) && (t.style === pin.style || !t.style || !pin.style);
  const bodies = others.filter((t) => near(t) && t.kind === "rectangle"), angle = ANGLE[side];
  const wide = (t: Thing) => Math.abs((t.points[1]![0] - t.points[0]![0]) * (t.points[1]![1] - t.points[0]![1])), body = bodies.sort((a, b) => wide(b) - wide(a))[0];
  if (!body || sideOf(pin.angle) === side) return { ...pin, angle };
  const [xs, ys] = ([0, 1] as const).map((k) => body.points.map((p) => p[k]).sort((a, b) => a - b)) as [[number, number], [number, number]];
  const there = others.filter((t) => near(t) && t.kind === "pin" && sideOf(t.angle) === side).map((t) => t.points[0]!), upright = side === "left" || side === "right", k = upright ? 1 : 0;
  const first = (upright ? ys[0] : xs[0]) + 2.54, along = there.length ? Math.max(...there.map((p) => p[k])) + 2.54 : first;
  const out = side === "left" ? xs[0] - pin.length : side === "right" ? xs[1] + pin.length : side === "top" ? ys[0] - pin.length : ys[1] + pin.length;
  return { ...pin, angle, points: [upright ? [neat(out), neat(along)] : [neat(along), neat(out)]] };
}

/** How many units it has. */
export const unitsOf = ({ units, items }: Draft): number => Math.max(1, ...units.map((u) => u.unit), ...items.map((i) => i.unit));
/** 1 is A, and 27 is AA. */
export const letterOf = (unit: number): string => (unit > 26 ? letterOf(Math.floor((unit - 1) / 26)) : "") + String.fromCharCode(65 + ((unit - 1) % 26));
/** The same symbol for a net that only its sheet has. */
export const forOneSheet = (d: Draft): Draft => ({
  ...d, name: `${d.name}_Sheet`, power: "local",
  // KiCad says in all of them what they do.
  fields: d.fields.map((f) => (f.name === "Description" ? { ...f, said: f.said.replace(/\bglobal label\b/, "local label") } : f)),
});
/** Its ways to be drawn. */
export const stylesOf = ({ demorgan, styles, units, items }: Draft): string[] => {
  const most = Math.max(1, demorgan ? 2 : 1, styles.length, ...units.map((u) => u.style), ...items.map((i) => i.style));
  return Array.from({ length: most }, (_, n) => styles[n] ?? (demorgan ? ["Usual", "De Morgan"][n] : undefined) ?? `Style ${n + 1}`);
};

/** With one more unit: a copy of the last one, whose pins get numbers of their own. */
export function withUnit(draft: Draft): Draft {
  const from = unitsOf(draft), items = [...draft.items];
  for (const i of draft.items.filter((i) => i.unit === from)) items.push({ ...i, unit: from + 1, ...(i.kind === "pin" && { number: nextNumber(items.filter((p) => p.kind === "pin")) }) });
  return { ...draft, items, units: [...draft.units, { unit: from + 1, style: 1, name: "" }] };
}
export const withoutUnit = (draft: Draft, unit: number): Draft => {
  const left = <T extends { unit: number }>(all: T[]) => all.filter((i) => i.unit !== unit).map((i) => (i.unit > unit ? { ...i, unit: i.unit - 1 } : i));
  return { ...draft, items: left(draft.items), units: left(draft.units) };
};

export const field = (draft: Draft, name: string): string => draft.fields.find((f) => f.name === name)?.said ?? "";
/** KiCad's notes are kept out of sight. An empty one of those that not every symbol has is none. */
export function withField(draft: Draft, name: string, said: string): Draft {
  if (!said && name.startsWith("ki_")) return { ...draft, fields: draft.fields.filter((f) => f.name !== name) };
  if (draft.fields.some((f) => f.name === name)) return { ...draft, fields: draft.fields.map((f) => (f.name === name ? { ...f, said } : f)) };
  const fields = [...draft.fields], notes = fields.findIndex((f) => f.name.startsWith("ki_")), new_ = made("property", [[0, 0]], { unit: 0, style: 0, name, said, hidden: true });
  // The keywords come first, and then what fits.
  fields.splice(name === "ki_fp_filters" || notes < 0 ? fields.length : notes, 0, new_);
  return { ...draft, fields };
}
/** The value of a symbol is its name, unless somebody had another idea. */
export const renamed = (draft: Draft, name: string): Draft => ({ ...(field(draft, "Value") === draft.name ? withField(draft, "Value", name) : draft), name });

/** A row for each pin, to put them around a box again. */
export const rowsOf = ({ items }: Draft): PinRow[] =>
  items.filter((i) => i.kind === "pin" && i.style < 2).map(({ number, name, does, shape, angle, unit }) => ({ number, name, does, shape, side: sideOf(angle), unit, others: [] }));
/** The names and types of a table for the pins that are there. Gives how many got one, and the numbers that there is no pin for. */
export function filled(draft: Draft, rows: readonly PinRow[]): { draft: Draft; done: number; left: string[] } {
  const by = new Map(rows.map((r) => [r.number, r])), used = new Set<string>();
  const items = draft.items.map((i) => {
    const row = i.kind === "pin" ? by.get(i.number) : undefined;
    if (!row) return i;
    used.add(row.number);
    return { ...i, name: row.name, does: row.does === "unspecified" ? i.does : row.does, ...(row.others.length && { others: row.others.map((name) => ({ name, does: row.does, shape: "line" })) }) };
  });
  return { draft: { ...draft, items }, done: used.size, left: rows.filter((r) => !used.has(r.number)).map((r) => r.number) };
}

/** Beside where it was, for a copy. Pins get numbers of their own. */
export function copied(draft: Draft, things: readonly Thing[], by: Point): Thing[] {
  const pins = draft.items.filter((i) => i.kind === "pin");
  return things.map((t) => {
    const new_ = { ...moved(t, by), ...(t.kind === "pin" && { number: nextNumber(pins) }) };
    if (t.kind === "pin") pins.push(new_);
    return new_;
  });
}
