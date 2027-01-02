// What another name for a net changes, for the user to read before it is done.
import { type Named, plain } from "./labels.ts";
import { listed } from "./parts.ts";
import { piecesOf } from "./select.ts";
import type { Doc, Piece, Selection } from "./types.ts";

/** As the app says it. */
export interface Preview {
  was: string;
  now: string;
  changes: Named[];
  /** Other names that the net has, and keeps. */
  stay: Named[];
  /** All nets that are called otherwise then. */
  nets: [was: string, now: string][];
  on_board: number;
  rules: { pattern: string; class: string; now: string | null }[];
  in_rules: boolean;
  /** It is a bus that gets the name, with all nets in it. */
  is_bus: boolean;
}
/** A net, or a bus. */
export interface About {
  name: string;
  /** What is renamed: of a bus one of its nets. */
  net: string;
  said: Named[];
  /** The names of the bus, or of all that the net is in. */
  buses: Named[];
  /** What is in the bus, or what the net is called in those. */
  members: string[];
  pins: number;
  is_bus: boolean;
}

const KINDS: Record<Named["kind"], readonly [one: string, several: string]> = {
  "sheet-pin": ["pin of a sheet", "pins of sheets"], above: ["label for the sheet above", "labels for the sheet above"], label: ["label", "labels"],
  supply: ["supply of this sheet", "supplies of this sheet"], power: ["supply", "supplies"], global: ["label for the whole project", "labels for the whole project"],
};
const count = (n: number, [one, several]: readonly [string, string]) => `${n} ${n === 1 ? one : several}`;

/** By the sheet that they are on: "Left: 1 label, 2 supplies". `titleOf` is what the user calls a sheet. */
function bySheet(said: readonly Named[], titleOf: (place: string) => string, of: (kind: Named["kind"], all: Named[]) => string): string[] {
  const sheets = new Map<string, Map<Named["kind"], Named[]>>();
  for (const n of said) {
    const kinds = sheets.get(n.place) ?? new Map<Named["kind"], Named[]>();
    sheets.set(n.place, kinds.set(n.kind, [...(kinds.get(n.kind) ?? []), n]));
  }
  return [...sheets].map(([place, kinds]) => `${titleOf(place)}: ${[...kinds].map(([kind, all]) => of(kind, all)).join(", ")}`);
}

/** The names that can be changed, the one that it is called after first. Those of buses are last: all nets in them change too. */
export const namesOf = ({ name, said, buses, members, is_bus }: About): string[] => {
  const own = said.filter((s) => s.net === name).map((s) => s.text), inBuses = is_bus ? [] : members;
  return [...new Set([...own, ...said.map((s) => s.text), ...inBuses, ...buses.map((s) => s.text)].map(plain))];
};

export interface Told {
  title: string;
  lines: string[];
}
/** Empty if nothing changes. */
export function told(p: Preview, typed: string, titleOf: (place: string) => string): Told[] {
  if (!p.changes.length || (p.was === p.now && !p.nets.length && p.changes.every((c) => plain(c.text) === typed.trim()))) return [];
  const all: Told[] = [{ title: "On the sheets", lines: bySheet(p.changes, titleOf, (kind, all) => count(all.length, KINDS[kind])) }];
  const others = p.nets.filter(([was]) => was !== p.was);
  if (p.on_board) all.push({ title: "On the board", lines: [count(p.on_board, ["pad, track or zone", "pads, tracks and zones"])] });
  const moved = p.rules.filter((r) => r.now), lost = p.rules.filter((r) => !r.now);
  if (moved.length) all.push({ title: "In the net classes", lines: moved.map((r) => `${plain(r.pattern)} becomes ${plain(r.now!)}, in ${r.class}`) });
  const mind: string[] = [];
  if (p.stay.some((s) => s.net === p.now)) mind.push(`The net is ${p.now === p.was ? "still" : "then"} called ${plain(p.now)}, after another name that it has.`);
  if (p.is_bus) all.push({ title: "Nets", lines: p.nets.map(([was, now]) => `${plain(was)} becomes ${plain(now)}`) });
  else if (others.length) mind.push(`${listed(others.map(([was, now]) => `${plain(was)} becomes ${plain(now)}`))}: the same file is used there.`);
  for (const r of lost) mind.push(`${r.pattern} no longer puts it into ${r.class}.`);
  if (p.in_rules) mind.push("The project's own design rules name it. They stay as they are.");
  if (mind.length) all.push({ title: "Worth knowing", lines: mind });
  if (p.stay.length) all.push({ title: "Other names of this net, which stay", lines: bySheet(p.stay, titleOf, (_, all) => listed([...new Set(all.map((n) => plain(n.text)))])) });
  return all;
}

export interface Where {
  sheet: string;
  id: string;
  name: string | null;
}
/** What net_at is asked: a wire, a label or a supply of what is selected on a sheet by its id, or else a net by its name. */
export function whereOf(doc: Doc | null, selection: Selection): Where | null {
  // A part and a sheet have pins on many nets.
  const is = (p: Piece) => !p.ref && p.kind !== "sheet" && p.items.some((i) => i.net), net = selection.find((s) => s.type === "net")?.key ?? null;
  const on = doc && (piecesOf(doc, selection).find(is) ?? (net === null ? undefined : [...doc.pieces.values()].find((p) => is(p) && p.items.some((i) => i.net === net))));
  return doc && on ? { sheet: doc.path, id: on.id, name: net } : net === null ? null : { sheet: "", id: "", name: net };
}
