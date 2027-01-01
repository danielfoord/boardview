// Which tracks and wires are joined.
import { Near } from "./near.ts";
import { type Box4, outlines, reach, touches } from "./outline.ts";
import { onPad } from "./pick.ts";
import { has, piecesOf, thing } from "./select.ts";
import type { Doc, Item, Point, Selection } from "./types.ts";

const isVia = (i: Item) => i.layer === "Vias";
const isLine = (i: Item) => !i.ref && (i.track || isVia(i) || /^(Wires|Buses)$/.test(i.layer));

/** The tracks, vias and wires that are joined to those selected, as far as the next pads. Of a net all of them. */
export function joined(doc: Doc, selection: Selection): Selection {
  const whole = new Set(selection.filter((s) => s.type === "net").map((s) => s.key));
  const start = new Set(piecesOf(doc, selection).flatMap((p) => p.items)), nets = new Set([...start].map((i) => i.net));
  const lines = doc.items.filter((i) => i.from && i.net && isLine(i) && (nets.has(i.net) || whole.has(i.net)));
  const found = new Set(lines.filter((i) => start.has(i) || whole.has(i.net!)));
  const near = new Near<Item>(), pads = new Near<Item>(), box = (i: Item) => reach(outlines(i));
  for (const i of lines) if (!found.has(i)) near.add(box(i), i);
  if (!doc.schematic) for (const i of doc.items) if (i.ref && i.w && nets.has(i.net)) pads.add(box(i), i);

  const ends = (i: Item): Point[] => (isVia(i) ? [[i.x, i.y]] : i.fill ? [] : [i.points![0]!, i.points!.at(-1)!]);
  const layer = (i: Item) => (isVia(i) || doc.schematic ? "" : i.layer);
  const spot = ([x, y]: Point): Box4 => [x, y, x, y];
  /** Whether a track ends on another, and not on a pad: what goes on from there is another track. */
  const endsOn = (a: Item, b: Item) => ends(a).some((e) => outlines(b).some((o) => touches(o, spot(e))) && ![...pads.at(spot(e))].some((p) => (!p.side || !layer(a) || p.side === layer(a)) && onPad(p, e, 0)));
  // It grows while this goes through it.
  for (const i of found)
    for (const other of near.at(box(i)))
      if (!found.has(other) && other.net === i.net && (!layer(i) || !layer(other) || layer(i) === layer(other)) && (endsOn(i, other) || endsOn(other, i))) found.add(other);
  const things = [...new Set([...found].map((i) => i.from!))].map(thing);
  return [...things, ...selection.filter((s) => s.type !== "net" && !has(things, s))];
}
