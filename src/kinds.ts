// What the pieces of KiCad's files are called, and what they are like.
import { dist } from "./kiviewer/model.js";
import { listed } from "./parts.ts";
import type { Doc, Piece } from "./types.ts";

/** What can be chosen to be selected or not. */
export const GROUPS = {
  part: "Parts and sheets",
  track: "Tracks and wires",
  via: "Vias and junctions",
  zone: "Zones",
  text: "Text and labels",
  shape: "Lines and shapes",
  other: "Everything else",
  locked: "What is locked",
} as const;
export type Group = keyof typeof GROUPS;

const KINDS: Record<string, [name: string, group: Group]> = {
  footprint: ["Part", "part"],
  module: ["Part", "part"],
  symbol: ["Power Symbol", "part"],
  sheet: ["Sheet", "part"],
  segment: ["Track", "track"],
  wire: ["Wire", "track"],
  bus: ["Bus", "track"],
  bus_entry: ["Bus Entry", "track"],
  via: ["Via", "via"],
  junction: ["Junction", "via"],
  zone: ["Zone", "zone"],
  text: ["Text", "text"],
  text_box: ["Text Box", "text"],
  table: ["Table", "text"],
  label: ["Label", "text"],
  global_label: ["Global Label", "text"],
  hierarchical_label: ["Hierarchical Label", "text"],
  netclass_flag: ["Net Class Flag", "text"],
  directive_label: ["Net Class Flag", "text"],
  line: ["Line", "shape"],
  polyline: ["Line", "shape"],
  arc: ["Arc", "shape"],
  rect: ["Rectangle", "shape"],
  rectangle: ["Rectangle", "shape"],
  circle: ["Circle", "shape"],
  poly: ["Shape", "shape"],
  curve: ["Curve", "shape"],
  bezier: ["Curve", "shape"],
  dimension: ["Dimension", "other"],
  image: ["Picture", "other"],
  no_connect: ["No Connect", "other"],
};

const kind = (p: Piece): [name: string, group: Group] => {
  // An arc on a sheet is a drawing, and on a board a track.
  if (p.kind === "arc" && p.items[0]?.track) return KINDS.segment!;
  return KINDS[p.kind.replace(/^gr_/, "")] ?? ["Drawing", "other"];
};
export const nameOf = (p: Piece) => (p.ref ? "Part" : kind(p)[0]);
export const groupOf = (p: Piece) => kind(p)[1];
export const plural = (name: string, n: number) => (n === 1 ? name : name === "Bus" ? "Buses" : name === "Bus Entry" ? "Bus Entries" : name === "Text Box" ? "Text Boxes" : name.endsWith("s") ? name : `${name}s`);

/** "R1", "R1 and R2", "3 Wires", or "5 Things" if they are of several kinds. */
export function called(pieces: readonly Piece[]): string {
  const refs = [...new Set(pieces.flatMap((p) => p.ref ?? []))], names = new Set(pieces.map(nameOf)), [name] = names;
  if (refs.length && refs.length < 4 && names.size === 1) return listed(refs);
  return pieces.length === 1 ? name! : `${pieces.length} ${names.size === 1 ? plural(name!, pieces.length) : "Things"}`;
}

const mm = (v: number) => `${Number(v.toFixed(3))} mm`;

/** What there is to say about one that isn't a part. Its net is said elsewhere. */
export function factsAbout(p: Piece, doc: Doc): [string, string | undefined][] {
  const [first] = p.items, { layer, points, width, str } = first!;
  const layers = [...new Set(p.items.map((i) => i.layer))].map((l) => doc.names?.[l] ?? l);
  const line = ["track", "shape"].includes(groupOf(p)), open = points && !first!.fill;
  return [
    ["Text", str],
    ["Layer", doc.schematic || layer === "Vias" ? undefined : layers.join(", ")],
    ["Width", line && open && width ? mm(width) : undefined],
    ["Length", line && open && groupOf(p) === "track" ? mm(points.slice(1).reduce((sum, q, n) => sum + dist(points[n], q), 0)) : undefined],
    ["Size", p.kind === "via" ? mm(first!.w!) : str !== undefined && first!.size ? mm(first!.size) : undefined],
    ["Hole", p.kind === "via" ? mm(first!.hole!) : undefined],
    ["Locked", p.locked ? "Yes" : undefined],
  ];
}
