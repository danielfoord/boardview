// A footprint in its editor, as footprint.rs has it, and what the page needs to know about pads and the numbers of a datasheet.
import { inside } from "./outline.ts";
import { around, type Line, lines, mirrored as mirroredShape, moved, neat, type Shape } from "./shapes.ts";
import type { Point } from "./types.ts";
import { parseLength } from "./units.ts";

/** A pad, a field or something drawn. */
export interface Mark extends Omit<Shape, "length"> {
  width: number;
  dash: string;
  /** A pad has several. */
  layers: string[];
  number: string;
  name: string;
  /** How wide and how thick letters are. */
  wide: number;
  thick: number;
  bold: boolean;
  italic: boolean;
  hidden: boolean;
  does: string;
  shape: string;
  sizes: Point;
  /** Two that differ are a slot. */
  hole: Point;
  beside: Point;
  round: number;
  chamfer: number;
  cut: string[];
  slant: Point;
  /** What a custom pad is made of, around its middle. */
  parts: Mark[];
  anchor: string;
  property: string;
  mask: number | null;
  paste: number | null;
  pasteRatio: number | null;
  clearance: number | null;
  zone: number | null;
  spoke: number | null;
  /** As it was read. Nothing for a new one. */
  text: string;
  length: number;
}
export interface Model {
  path: string;
  hidden: boolean;
  offset: [number, number, number];
  scale: [number, number, number];
  rotate: [number, number, number];
  text: string;
}
export interface Pattern {
  name: string;
  about: string;
  tags: string;
  mount: string;
  flags: string[];
  jumpers: boolean | null;
  ties: string[];
  mask: number | null;
  paste: number | null;
  pasteRatio: number | null;
  clearance: number | null;
  zone: number | null;
  fields: Mark[];
  items: Mark[];
  models: Model[];
  rest: string[];
  text: string;
}
/** The least and the most that something measures. */
export type Range = [number, number];
/** What a datasheet says about a part, as package.rs has it. */
export interface Measures {
  kind: string;
  pins: number;
  across: number;
  pitch: number;
  between: number;
  body: [Range, Range];
  span: [Range, Range];
  lead: [Range, Range];
  pad: Point;
  apart: Point;
  thermal: Point;
  vias: Point;
  via: Point;
  marked: boolean;
  count: string;
  empty: Point;
}

const NOTHING: Mark = {
  kind: "", points: [], angle: 0, radius: 0, width: 0, dash: "", fill: "", layers: [], number: "", name: "", said: "", size: 1, wide: 1, thick: 0.15, bold: false, italic: false, justify: "", hidden: false,
  does: "", shape: "", sizes: [0, 0], hole: [0, 0], beside: [0, 0], round: 0, chamfer: 0, cut: [], slant: [0, 0], parts: [], anchor: "", property: "", mask: null, paste: null, pasteRatio: null, clearance: null, zone: null, spoke: null, text: "", length: 0,
};
/** As KiCad's librarians draw it. */
export const widthOn = (layer: string): number => (layer.endsWith(".SilkS") ? 0.12 : layer.endsWith(".CrtYd") ? 0.05 : 0.1);
/** A new one of its kind. */
export function made(kind: string, points: Point[], layer: string, more: Partial<Mark> = {}): Mark {
  const drawn = /^(line|rectangle|circle|arc|polygon|bezier)$/.test(kind) && { dash: "solid", width: widthOn(layer), fill: kind === "polygon" ? "yes" : /^(rectangle|circle)$/.test(kind) ? "no" : "" };
  return { ...NOTHING, kind, points, layers: [layer], ...drawn, ...(kind === "text" && { name: "user" }), ...more };
}

const CUTS = ["bottom_right", "bottom_left", "top_left", "top_right"];
/** What a pad covers around its own middle, before it is turned. */
function covers({ shape, sizes: [w, h], round, chamfer, cut, slant, anchor, parts }: Mark): Line[] {
  const short = Math.min(w, h), part = shape === "custom" ? anchor : shape, r = part === "circle" ? w / 2 : part === "oval" ? short / 2 : part === "roundrect" ? short * Math.min(round, 0.5) : 0, tall = part === "circle" ? w : h;
  const off = part === "roundrect" ? short * Math.min(chamfer, 0.5) : 0, points: Point[] = [];
  if (part === "trapezoid") {
    const [u, v] = [slant[1] / 2, slant[0] / 2];
    points.push([-w / 2 - u, h / 2 + v], [w / 2 + u, h / 2 - v], [w / 2 - u, -h / 2 + v], [-w / 2 + u, -h / 2 - v]);
  } else
    CUTS.forEach((name, n) => {
      const a = n === 0 || n === 3 ? 1 : -1, b = n < 2 ? 1 : -1, [x, y] = [(a * w) / 2, (b * tall) / 2];
      if (off && cut.includes(name)) {
        const ends: [Point, Point] = [[x, y - b * off], [x - a * off, y]];
        points.push(...(n % 2 ? [ends[1], ends[0]] : ends));
      } else if (r) for (let k = 0; k <= 8; k++) points.push([x - a * r + r * Math.cos(((n + k / 8) * Math.PI) / 2), y - b * r + r * Math.sin(((n + k / 8) * Math.PI) / 2)]);
      else points.push([x, y]);
    });
  return [{ points, closed: true }, ...(shape === "custom" ? parts.flatMap((p) => lines(p)) : [])];
}
/** From the middle of a pad to where that is in the footprint. */
const out = ({ points: [at], angle, beside }: Mark) => ([x, y]: Point): Point => {
  const [u, v] = around([x + beside[0], y + beside[1]], [0, 0], angle);
  return [neat(at![0] + u), neat(at![1] + v)];
};
export const linesOf = (m: Mark): Line[] => (m.kind === "pad" ? covers(m).map(({ points, closed }) => ({ points: points.map(out(m)), closed })) : lines(m));

/** With its corners, and what else isn't the same on both sides, on the other one. */
export function mirrored(m: Mark, about: Point, down: boolean): Mark {
  if (m.kind !== "pad") return mirroredShape(m, about, down);
  const k = down ? 1 : 0, at = mirroredShape({ ...m, kind: "point" }, about, down).points, names: Record<string, string> = down ? { top: "bottom", bottom: "top" } : { left: "right", right: "left" };
  const beside: Point = [...m.beside], slant: Point = [...m.slant];
  beside[k] = neat(-beside[k]);
  // Of a trapezoid that is longer at the left, or at the bottom.
  slant[k] = neat(-slant[k]);
  return { ...m, points: at, angle: (360 - m.angle) % 360, beside, slant, cut: m.cut.map((c) => c.split("_").map((w) => names[w] ?? w).join("_")), parts: m.parts.map((p) => mirroredShape(p, [0, 0], down)) };
}

/** The number after the highest one. */
export function nextNumber(pads: readonly Mark[]): string {
  const all = pads.map((p) => /^([A-Za-z]*)(\d+)$/.exec(p.number)).filter((m) => m !== null), last = all.at(-1);
  if (!last) return pads.some((p) => p.number) ? "" : "1";
  return last[1]! + (Math.max(...all.filter((m) => m[1] === last[1]).map((m) => Number(m[2]))) + 1);
}
export const PADS: Record<string, Partial<Mark>> = {
  smd: { does: "smd", shape: "roundrect", sizes: [1.5, 0.6], round: 0.25, layers: ["F.Cu", "F.Mask", "F.Paste"] },
  through_hole: { does: "thru_hole", shape: "circle", sizes: [1.6, 1.6], hole: [0.8, 0.8], layers: ["*.Cu", "*.Mask"] },
};
/** A pad like the one before it. */
export function nextPad(draft: Pattern, at: Point): Mark {
  const pads = draft.items.filter((i) => i.kind === "pad" && i.number), last = pads.at(-1);
  return { ...(last ?? made("pad", [at], "F.Cu", PADS[draft.mount] ?? PADS.smd)), points: [at], number: nextNumber(pads), text: "" };
}
/** Beside where it was, for a copy. Pads get numbers of their own. */
export function copied(draft: Pattern, marks: readonly Mark[], by: Point): Mark[] {
  const pads = draft.items.filter((i) => i.kind === "pad");
  return marks.map((m) => {
    const new_ = { ...moved(m, by), text: "", ...(m.kind === "pad" && m.number && { number: nextNumber(pads) }) };
    if (m.kind === "pad") pads.push(new_);
    return new_;
  });
}

/** On which sides a pad has copper, an opening in the solder mask, or solder paste: "F", "B", "*" for both, or "" for none. */
export const sidesOf = ({ layers }: Mark, of: string): string => {
  const has = (side: string) => layers.includes(`${side}.${of}`) || layers.includes(`*.${of}`);
  return has("F") && has("B") ? "*" : has("F") ? "F" : has("B") ? "B" : "";
};
const USUAL = ["Cu", "Mask", "Paste"];
/** With another side for one of those. */
export function withSides(m: Mark, of: string, side: string): Mark {
  const now: Record<string, string> = Object.fromEntries(USUAL.map((o) => [o, o === of ? side : sidesOf(m, o)])), others = m.layers.filter((l) => !USUAL.some((o) => l.endsWith(`.${o}`)) || /^In\d/.test(l));
  return { ...m, layers: [...USUAL.flatMap((o) => (now[o] === "*" && o === "Paste" ? ["F.Paste", "B.Paste"] : now[o] ? [`${now[o]}.${o}`] : [])), ...others] };
}
/** With what another type needs: a hole, or none, and the layers that go with that. */
export function withType(m: Mark, does: string): Mark {
  const holes = does.includes("thru_hole"), had = m.does.includes("thru_hole");
  if (holes === had) return { ...m, does, number: does === "np_thru_hole" ? "" : m.number };
  const short = Math.min(...m.sizes), size = neat(Math.round(short * 50) / 100);
  return { ...m, does, number: does === "np_thru_hole" ? "" : m.number, hole: holes ? [size, size] : [0, 0], beside: [0, 0], layers: holes ? ["*.Cu", "*.Mask"] : ["F.Cu", "F.Mask", "F.Paste"] };
}

/** A place in something, as far in as there is. */
function within(all: Point[]): Point {
  const box = [0, 1].map((k) => [Math.min(...all.map((p) => p[k as 0 | 1])), Math.max(...all.map((p) => p[k as 0 | 1]))] as const), middle: Point = [(box[0]![0] + box[0]![1]) / 2, (box[1]![0] + box[1]![1]) / 2];
  if (inside(all, middle)) return middle;
  const y = middle[1] + 1e-7, cuts = all.flatMap((p, n) => {
    const q = all[(n + 1) % all.length]!;
    return p[1] > y !== q[1] > y ? [p[0] + ((q[0] - p[0]) * (y - p[1])) / (q[1] - p[1])] : [];
  }).sort((a, b) => a - b);
  const widest = cuts.flatMap((x, n) => (n % 2 ? [[x - cuts[n - 1]!, (x + cuts[n - 1]!) / 2] as const] : [])).sort((a, b) => b[0] - a[0])[0];
  return widest ? [widest[1], middle[1]] : all[0]!;
}
const CLOSED = ["rectangle", "circle", "polygon"];
/** Whether these can be one pad: at most one that there is already, and shapes. */
export const canJoin = (all: readonly Mark[]): boolean =>
  all.length > (all.some((m) => m.kind === "pad") ? 1 : 0) && all.filter((m) => m.kind === "pad").length < 2 && all.every((m) => m.kind === "pad" || /^(line|arc|bezier)$/.test(m.kind) || CLOSED.includes(m.kind)) && all.some((m) => m.kind === "pad" || CLOSED.includes(m.kind));

/** A custom pad of some shapes. Tracks end in the pad that is among them, or else in the middle of the first one. */
export function joined(all: readonly Mark[], number: string): Mark {
  const pad = all.find((m) => m.kind === "pad"), shapes = all.filter((m) => m !== pad), first = shapes.find((m) => CLOSED.includes(m.kind));
  const at = pad ? pad.points[0]! : first!.kind === "circle" ? first!.points[0]! : within(linesOf(first!)[0]!.points), angle = pad?.angle ?? 0;
  const own = ([x, y]: Point): Point => around([x - at[0], y - at[1]], [0, 0], -angle);
  const part = (m: Mark): Mark => {
    const flat = m.kind === "rectangle" && angle % 90 !== 0 ? { ...m, kind: "polygon", points: linesOf(m)[0]!.points } : m, closed = CLOSED.includes(m.kind);
    return { ...NOTHING, kind: flat.kind, points: flat.points.map(own), radius: m.radius, width: closed ? 0 : m.width, fill: closed ? "yes" : "" };
  };
  const before = pad?.shape === "custom" ? pad.parts : [], round = pad?.shape === "circle" || pad?.anchor === "circle";
  const base: Mark = pad ?? { ...made("pad", [[neat(at[0]), neat(at[1])]], "F.Cu", PADS.smd), number, sizes: [0.1, 0.1] };
  return { ...base, shape: "custom", anchor: pad && !round ? "rect" : "circle", beside: [0, 0], parts: [...before, ...shapes.map(part)] };
}
/** The shapes of a custom pad, and the pad without them. */
export function apart(pad: Mark): Mark[] {
  const layer = pad.layers.find((l) => l.endsWith(".Cu"))?.replace("*", "F") ?? pad.layers[0] ?? "F.Cu", place = out(pad);
  const shape = (p: Mark): Mark => {
    const flat = p.kind === "rectangle" && pad.angle % 90 !== 0 ? { ...p, kind: "polygon", points: lines(p)[0]!.points } : p;
    return { ...flat, points: flat.points.map(place), layers: [layer], dash: "solid", text: "" };
  };
  return [{ ...pad, shape: pad.anchor === "rect" ? "rect" : "circle", parts: [] }, ...pad.parts.map(shape)];
}

/** What a datasheet says: "3", "2.9 3.1", "2.9 3.0 3.1", "2.9–3.1" or "3.0 ±0.1", with a unit if it isn't millimetres. Nothing is no measurement, and null isn't one. */
export function rangeOf(text: string): Range | null {
  const said = /^(.*?)\s*(mm|mils?|in|")?\s*$/i.exec(text)!, one = (s: string) => parseLength(`${s} ${said[2] ?? ""}`, "mm"), whole = said[1]!.replace(/\b(min|nom|max|typ)\b\.?/gi, " ").trim();
  if (!whole) return [0, 0];
  const around_ = /^(\S+)\s*(?:±|\+\/-|\+-)\s*(\S+)$/.exec(whole), all = around_ ? [around_[1]!, around_[2]!] : whole.split(/\s*[–—…/;]\s*|\s*\.\.\.?\s*|(?<=\d)\s*-\s*(?=[\d.])|\s+/);
  const numbers = all.map(one);
  if (numbers.some((n) => n === null || n < 0) || numbers.length > 3) return null;
  const [a, b] = numbers as number[], sorted = (numbers as number[]).toSorted((x, y) => x - y);
  return around_ ? [neat(a! - b!), neat(a! + b!)] : [neat(sorted[0]!), neat(sorted.at(-1)!)];
}
const range = (a: number, b = a): Range => [a, b];
const BLANK: Measures = { kind: "", pins: 0, across: 0, pitch: 0, between: 0, body: [range(0), range(0)], span: [range(0), range(0)], lead: [range(0), range(0)], pad: [0, 0], apart: [0, 0], thermal: [0, 0], vias: [0, 0], via: [0, 0], marked: false, count: "", empty: [0, 0] };
/** A usual part of each kind, to begin with. */
export const SAMPLES: Record<string, Measures> = {
  two: { ...BLANK, kind: "two", pins: 2, body: [range(1.5, 1.7), range(0.7, 0.9)], lead: [range(0.7, 0.9), range(0.2, 0.5)] },
  rows: { ...BLANK, kind: "rows", pins: 8, pitch: 1.27, body: [range(3.8, 4), range(4.8, 5)], span: [range(5.8, 6.2), range(0)], lead: [range(0.31, 0.51), range(0.4, 1.27)] },
  sides: { ...BLANK, kind: "sides", pins: 16, pitch: 0.5, body: [range(2.9, 3.1), range(2.9, 3.1)], lead: [range(0.18, 0.3), range(0.3, 0.5)], thermal: [1.7, 1.7], vias: [2, 2], via: [0.3, 0.6] },
  holes: { ...BLANK, kind: "holes", pins: 4, across: 2, pitch: 2.54, between: 7.62, body: [range(6.35), range(9.27)], lead: [range(0.36, 0.56), range(0)], count: "around" },
  balls: { ...BLANK, kind: "balls", pins: 8, across: 8, pitch: 0.8, body: [range(8.9, 9.1), range(8.9, 9.1)], lead: [range(0.4, 0.5), range(0)] },
};

export const field = (draft: Pattern, name: string): string => draft.fields.find((f) => f.name === name)?.said ?? "";
export function withField(draft: Pattern, name: string, said: string): Pattern {
  if (draft.fields.some((f) => f.name === name)) return { ...draft, fields: draft.fields.map((f) => (f.name === name ? { ...f, said } : f)) };
  return { ...draft, fields: [...draft.fields, { ...made("property", [[0, 0]], "F.Fab"), name, said, hidden: true }] };
}
/** The value of a footprint is its name, unless somebody had another idea. */
export const renamed = (draft: Pattern, name: string): Pattern => ({ ...(field(draft, "Value") === draft.name ? withField(draft, "Value", name) : draft), name });

/** Where a file is for KiCad: from the project if it is in there. */
export function modelPath(file: string, project: string): string {
  const [path, folder] = [file, project].map((p) => p.replaceAll("\\", "/")) as [string, string], home = folder.slice(0, folder.lastIndexOf("/") + 1);
  return path.startsWith(home) ? `\${KIPRJMOD}/${path.slice(home.length)}` : path;
}
