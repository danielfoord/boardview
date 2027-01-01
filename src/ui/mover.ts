// Moving, turning, mirroring and deleting what is selected. What it will be is drawn over the picture, and the app is
// asked to do it once it is put down.

import { type Act, junction, placing, removing } from "../acts.ts";
import { INK } from "../colours.ts";
import { type Changes, dotsFor, follow, spare, type Wiring, wiringOf } from "../follow.ts";
import { anchorAt, onGrid } from "../grid.ts";
import { called } from "../kinds.ts";
import { outlines, reach } from "../outline.ts";
import type { Drag, Pane, Pointer } from "../pane.ts";
import { Loose } from "../scene.ts";
import { piecesOf, thing } from "../select.ts";
import { type Step, through, tidy } from "../steps.ts";
import type { Doc, Piece, Point } from "../types.ts";
import { begin as doing } from "./doing.ts";
import { act, onOtherEdit } from "./edit.ts";
import { gridOf, showPoint } from "./grid.ts";
import { hiddenOf } from "./layers.ts";
import { current } from "./layout.ts";
import { notice } from "./notice.ts";
import { onPlaceChange, type Place } from "./place.ts";
import { select } from "./selection.ts";
import { page, panes, shown, type Tab } from "./shown.ts";
import { mark, type Snapped, snapped } from "./snap.ts";

/** What is pasted: each copy as the app made it ready, and where it goes before all are moved together. */
export interface Copy {
  text: string;
  doc: Doc;
  steps: Step[];
}

interface Moving {
  tab: Tab;
  pane: Pane;
  doc: Doc;
  pieces: ReadonlySet<Piece>;
  /** The place on it that is put on others, where it was before. */
  grip: Point;
  /** From there to the pointer. */
  off: Point;
  /** Turns and mirrors, before it is moved. */
  steps: Step[];
  by: Point;
  to: Snapped | null;
  /** The wires come along. */
  wires: boolean;
  wiring: Wiring | null;
  /** What becomes of the wires, once that is known for where it is now. */
  followed: Changes | null;
  loose: Loose[];
  /** It isn't on the drawing yet. `pieces` are those of the first. */
  copies: Copy[] | null;
  verb: "Paste" | "Place";
  /** What the picture is without. */
  taken: ReadonlySet<Piece>;
  /** Puts it down a moment after the last arrow key. */
  later: number;
  /** Until the app has done it. */
  done: Promise<void> | null;
}

let now: Moving | null = null;
/** It only follows wires while it moves if that takes less than this, in milliseconds. Otherwise it does once it rests. */
const QUICK = 12;
const REST = 60;
/** After the last arrow key. */
const NUDGED = 500;
let slow = false, resting = 0;

const plus = (a: Point, b: Point): Point => [tidy(a[0] + b[0]), tidy(a[1] + b[1])];
const minus = (a: Point, b: Point): Point => [tidy(a[0] - b[0]), tidy(a[1] - b[1])];

/** What is selected, in the drawing it was selected in. */
export function chosen(): { pane: Pane; pieces: Piece[] } {
  const pane = shown.selectedIn ?? current();
  return { pane, pieces: pane.doc ? piecesOf(pane.doc, shown.selection) : [] };
}

/** Those that may be changed. Says which are locked. */
export function free(pieces: Piece[]): Piece[] {
  if (!page.canEdit || !pieces.length) return [];
  if (shown.mine) return notice("This is the version on the disk. Go back to yours to change something."), [];
  const locked = pieces.filter((p) => p.locked), rest = pieces.filter((p) => !p.locked);
  if (locked.length) notice(`${called(locked)} ${locked.length > 1 ? "are" : "is"} locked${rest.length ? `, and ${locked.length > 1 ? "stay where they are" : "stays where it is"}` : ""}.`);
  return rest;
}

const isHere = (m: Moving) => m.tab === shown && m.pane.doc === m.doc;
/** The one that is on its way in this drawing. */
function moving(pane?: Pane): Moving | null {
  if (now && !now.later && !now.done && !isHere(now)) drop();
  return now && !now.done && (!pane || now.pane === pane) ? now : null;
}
/** Whether something is held that the next click puts down. */
export const holds = (pane?: Pane): boolean => moving(pane) !== null;

/** Called when something is taken up or let go that is to be pasted. */
let onPasting: (pieces: ReadonlySet<Piece> | null, verb?: Moving["verb"]) => void = () => {};
export const onPastingChange = (then: typeof onPasting): void => void (onPasting = then);

function drop(): void {
  if (!now) return;
  if (now.copies) onPasting(null);
  clearTimeout(now.later);
  clearTimeout(resting);
  now.pane.take(new Set());
  now = null;
  doing();
  document.body.classList.remove("carries");
}

/** In the middle of several things, on the grid. One by itself turns about the place that KiCad says it has. */
function middle(doc: Doc, pieces: readonly Piece[]): Point {
  const [only] = pieces;
  if (pieces.length === 1 && only!.at && only!.kind !== "sheet") return only!.at;
  const [left, top, right, bottom] = reach(pieces.flatMap((p) => p.items.flatMap(outlines)));
  return onGrid([(left + right) / 2, (top + bottom) / 2], gridOf(doc));
}

/** As it is drawn over the picture, turned and mirrored but not moved. */
const looseOf = ({ doc, copies, steps, pane }: Moving, pieces: Iterable<Piece>) =>
  copies ? copies.map((c) => new Loose(c.doc, c.doc.pieces.values(), [...c.steps, ...steps], pane.view.flipped)) : [new Loose(doc, pieces, steps, pane.view.flipped)];

function begin(pane: Pane, pieces: Piece[], wires: boolean, at: Pointer | null): Moving {
  const doc = pane.doc!, set = new Set(pieces), mine = (_: unknown, p: Piece) => set.has(p);
  // Where the pointer holds it, if that is a pin or an end. Else the place that it has in the file.
  const close = at && anchorAt(doc, at.at, at.reach, mine), only = pieces.length === 1 ? pieces[0]!.at : undefined;
  const grip = close?.at ?? only ?? (at && anchorAt(doc, at.at, Infinity, mine)?.at) ?? pieces[0]!.at ?? middle(doc, pieces);
  document.body.classList.add("carries");
  return (now = {
    tab: shown, pane, doc, pieces: set, grip, off: at ? minus(at.at, grip) : [0, 0], steps: [], by: [0, 0], to: null, wires: wires && doc.schematic,
    wiring: doc.schematic ? wiringOf(doc) : null, followed: null, loose: [new Loose(doc, set, [], pane.view.flipped)], copies: null, verb: "Paste", taken: new Set(), later: 0, done: null,
  });
}

/** What becomes of the wires, for where it is now. */
function followed(m: Moving): Changes {
  const to = through([...m.steps, { move: m.by }]);
  if (m.copies) return (m.followed ??= { moved: new Set(), shifted: [], lines: [], removed: [], added: [], junctions: [] });
  return (m.followed ??= m.wiring ? follow(m.wiring, m.pieces, to, m.wires) : { moved: new Set(m.pieces), shifted: [], lines: [], removed: [], added: [], junctions: [] });
}

/** Call after it has gone somewhere else. */
function show(m: Moving): void {
  m.followed = null;
  const look = () => {
    if (m !== now) return;
    const from = performance.now(), { moved, lines, removed, shifted } = followed(m);
    slow = performance.now() - from > QUICK;
    const taken = new Set([...moved, ...removed, ...lines.map((l) => l.from), ...shifted.map((s) => s.from)]);
    if ([...moved].some((p) => !m.taken.has(p))) m.loose = looseOf(m, moved);
    m.pane.take((m.taken = taken));
  };
  clearTimeout(resting);
  if (!slow || !m.taken.size) look();
  else resting = window.setTimeout(look, REST);
  showPoint(plus(m.grip, m.by), m.grip);
  m.pane.draw();
}

function carry(m: Moving, p: Pointer): void {
  const held = minus(p.at, m.off);
  m.to = snapped(m.pane, { ...p, at: held }, (from) => !m.pieces.has(from) && !m.taken.has(from));
  m.by = minus(m.to.at, m.grip);
  show(m);
}

const changed = (m: Moving) => m.copies !== null || m.steps.length > 0 || m.by.some((v) => v !== 0);
const verb = (steps: Step[]) => (steps.some((s) => "move" in s) ? "Move" : steps.every((s) => "turn" in s) ? "Turn" : "Mirror");

/** Has the app do it. What is drawn over the picture stays until the drawing has it. */
function put(m: Moving): Promise<void> {
  clearTimeout(m.later);
  clearTimeout(resting);
  if (!changed(m)) return drop(), Promise.resolve();
  const steps: Step[] = [...m.steps, ...(m.by.some((v) => v !== 0) ? [{ move: m.by }] : [])];
  if (m.copies) return putCopies(m, m.copies, steps);
  const what = `${verb(steps) === "Mirror" && !m.doc.schematic ? "Flip" : verb(steps)} ${called([...m.pieces])}`, acts = placing(followed(m), steps);
  return (m.done = act(m.tab, what, m.doc.file, acts).finally(() => m === now && drop()));
}

/** Puts what was pasted on the drawing, and selects it. */
function putCopies(m: Moving, copies: Copy[], steps: Step[]): Promise<void> {
  const all = copies.map((c) => ({ text: c.text, steps: [...c.steps, ...steps] })), before = new Set(m.doc.pieces.keys());
  const dots = m.wiring ? dotsFor(m.wiring, copies.map((c, n) => ({ pieces: c.doc.pieces.values(), to: through(all[n]!.steps) }))) : [];
  const acts: Act[] = [...all.map((paste) => ({ paste })), ...(dots.length ? [{ add: { pieces: dots.map(junction) } }] : [])];
  const done = act(m.tab, `${m.verb} ${called([...m.pieces])}${copies.length > 1 ? `, ${copies.length} times` : ""}`, m.doc.file, acts);
  return (m.done = done.finally(() => {
    if (m === now) drop();
    const { doc } = m.pane;
    if (m.tab === shown && doc?.path === m.doc.path) select([...doc.pieces.values()].filter((p) => !before.has(p.id)).map(thing), m.pane);
  }));
}

/** Has copies hang on the pointer, until a click puts them down. */
export async function hold(pane: Pane, copies: Copy[], at: Pointer | null, verb: Moving["verb"] = "Paste"): Promise<void> {
  await settle();
  const of = copies[0]!.doc, pieces = [...of.pieces.values()], only = pieces.length === 1 ? pieces[0]!.at : undefined, about = middle(of, pieces);
  const grip = only ?? anchorAt(of, about, Infinity)?.at ?? about, { x, y } = pane.view;
  const m = (now = { ...begin(pane, pieces, false, null), copies, verb, grip, off: [0, 0] });
  m.loose = looseOf(m, pieces);
  onPasting(m.pieces, verb);
  doing(`${verb} ${called(pieces)}`, "Click or Enter puts it down, Esc lets go of it");
  if (at) return carry(m, at);
  m.by = minus(onGrid([x, y], gridOf(m.doc)), grip);
  show(m);
}
/** Puts copies down at once, where they are. */
export async function putAtOnce(pane: Pane, copies: Copy[]): Promise<void> {
  await settle();
  const m = (now = { ...begin(pane, [...copies[0]!.doc.pieces.values()], false, null), copies });
  m.loose = looseOf(m, []);
  await put(m);
}
/** What hangs there with other references, or as often as it is wanted. It stays where it is. */
export function holdOthers(copies: Copy[]): void {
  const m = moving();
  if (!m?.copies) return;
  m.copies = copies;
  m.loose = looseOf(m, []);
  m.pane.draw();
}
export const held = (): Piece[] => [...(now?.pieces ?? [])];
/** Where it was taken from. */
export const gripOf = (): Point => now?.grip ?? [0, 0];
/** The size of what is pasted, and of the grid it goes on. */
export const roomOf = (doc: Doc, pieces: readonly Piece[]): { size: Point; grid: number; first: Point } => {
  const [left, top, right, bottom] = reach(pieces.flatMap((p) => p.items.flatMap(outlines)));
  return { size: [right - left, bottom - top], grid: gridOf(doc).size, first: middle(doc, pieces) };
};

/** Takes up what is selected, or what is under the pointer. The next click puts it down. */
export function take(wires: boolean, at: (pane: Pane) => Pointer | null): void {
  if (now) return;
  const { pane, pieces } = chosen(), all = free(pieces);
  if (!all.length) return;
  const p = at(pane);
  show(begin(pane, all, wires, p));
  doing(`Move ${called(all)}`, "Click or Enter puts it down, Esc leaves it where it was");
  // Without a pointer it is held where it is, for the arrow keys.
  if (!p) now!.off = [0, 0];
}

/** Has things go along with the pointer until the button is let go. */
export function dragging(pane: Pane, pieces: Piece[], from: Pointer): Drag | null {
  if (now) return null;
  const all = free(pieces);
  if (!all.length) return { move: () => {}, end: () => {}, cancel: () => {} };
  const m = begin(pane, all, true, from);
  doing(`Move ${called(all)}`, "Let go to put it down, Esc leaves it where it was");
  return { move: (p) => m === now && carry(m, p), end: (p) => m === now && !m.done && (carry(m, p), void put(m)), cancel: () => void (m === now && drop()) };
}

export function carryTo(pane: Pane, p: Pointer | null): void {
  const m = moving(pane);
  if (m && p && !m.later) carry(m, p);
}
export function putDown(pane: Pane, p: Pointer): void {
  const m = moving(pane);
  if (!m) return;
  if (!m.later) carry(m, p);
  void put(m);
}
/** Puts it down where it is. */
export const putHere = (): void => void (now && !now.done && put(now));

/** Leaves it where it was. Whether there was something. */
export function letGo(): boolean {
  if (!now || now.done) return false;
  drop();
  return true;
}

/** For Escape. What the arrow keys moved is there already, so that stays, and can be undone. */
export function stepBack(): boolean {
  if (!now?.later || now.done) return letGo();
  void put(now);
  return true;
}

/** Finishes what the arrow keys began, before something else is done. What the pointer holds goes back. */
async function settle(): Promise<void> {
  if (now?.done) await now.done;
  else if (now?.later) await put(now);
  else drop();
}
onOtherEdit(settle);

/** Changes what is selected by one step where it is, or what is held. */
async function change(step: (about: Point) => Step): Promise<void> {
  if (now?.later || now?.done) await settle();
  const held = moving();
  if (held) {
    held.steps.push(step(held.grip));
    held.loose = looseOf(held, held.taken.size ? followed(held).moved : held.pieces);
    return show(held);
  }
  const { pane, pieces } = chosen(), all = free(pieces);
  if (!all.length) return;
  const m = begin(pane, all, false, null);
  m.steps.push(step(middle(m.doc, all)));
  m.loose = looseOf(m, all);
  show(m);
  await put(m);
}

/** Against the clock, as it is seen. */
export const turn = (by: number) => void change((about) => ({ turn: { about, by: chosen().pane === panes.board && shown.flipped ? -by : by } }));
/** To the other side of the board. */
export function flipOver(): void {
  if ((now?.pane ?? chosen().pane) === panes.board) void change((about) => ({ mirror: { about, down: false } }));
}
export function mirror(down: boolean): void {
  if ((now?.pane ?? chosen().pane) === panes.schematic) void change((about) => ({ mirror: { about, down } }));
}

/** By so many steps of the grid. Whether there is something to move. */
export function nudge(right: number, down: number): boolean {
  let m = now && !now.done && isHere(now) ? now : null;
  if (now && !m) return true;
  if (!m) {
    const { pane, pieces } = chosen();
    if (!page.canEdit || !pieces.length) return false;
    const all = free(pieces);
    if (!all.length) return true;
    m = begin(pane, all, true, null);
    m.later = 1;
  }
  const { size } = gridOf(m.doc);
  m.by = plus(m.by, [(m.pane.view.flipped ? -right : right) * size, down * size]);
  if (m.later) {
    clearTimeout(m.later);
    const mine = m;
    m.later = window.setTimeout(() => mine === now && !mine.done && void put(mine), NUDGED);
  }
  show(m);
  return true;
}

/** What takes a thing to what was typed. */
function stepsTo({ at, angle = 0, mirrored }: Piece, to: Place): Step[] {
  const by = to.angle === undefined ? 0 : (to.angle - angle) * (mirrored ? -1 : 1), move = minus([to.x ?? at![0], to.y ?? at![1]], at!);
  return [
    ...(by % 360 ? [{ turn: { about: at!, by } }] : []),
    ...(to.back === undefined ? [] : [{ mirror: { about: at!, down: false } }]),
    ...(move.some((v) => v !== 0) ? [{ move }] : []),
  ];
}

/** Gives things what was typed in the details. */
async function putAt(pane: Pane, pieces: Piece[], to: Place): Promise<void> {
  await settle();
  const all = free(pieces), [first] = all, { doc } = pane;
  if (!first || !doc) return;
  if (to.width !== undefined) return act(shown, `Width of ${called(all)}`, doc.file, [{ width: { ids: all.map((p) => p.id), width: to.width } }]);
  const ways = all.map((p) => stepsTo(p, to)), acts: Act[] = all.flatMap((p, n) => (ways[n]!.length ? [{ place: { ids: [p.id], steps: ways[n]! } }] : []));
  if (!acts.length) return;
  // The wires only follow one.
  if (all.length > 1 || !doc.schematic) return act(shown, `${to.back !== undefined ? "Flip" : verb(ways.flat())} ${called(all)}`, doc.file, acts);
  const m = begin(pane, [first], true, null), moved = ways[0]!.find((s) => "move" in s);
  m.steps = ways[0]!.filter((s) => !("move" in s));
  if (moved) m.by = moved.move;
  m.loose = looseOf(m, m.pieces);
  show(m);
  await put(m);
}

onPlaceChange((...all) => void putAt(...all));

export async function remove(): Promise<void> {
  if (now && !now.later && !now.done) drop();
  await settle();
  const { pane, pieces } = chosen(), all = free(pieces), doc = pane.doc;
  if (!all.length || !doc) return;
  const tab = shown, dots = doc.schematic ? spare(wiringOf(doc), new Set(all)) : [], acts: Act[] = removing([...all, ...dots]);
  await act(tab, `Delete ${called(all)}`, doc.file, acts);
  if (tab !== shown || !pane.doc) return;
  const left = pieces.filter((p) => pane.doc!.pieces.has(p.id));
  select(left.map(thing), pane);
}

export function paint(pane: Pane, ctx: CanvasRenderingContext2D, pixel: number): void {
  const m = now;
  if (m?.pane !== pane || m.doc !== pane.doc) return;
  const ink = INK[page.theme], scale = Math.hypot(ctx.getTransform().a, ctx.getTransform().b), way = { scale, pixel: pixel * scale, hidden: hiddenOf(m.doc), theme: page.theme };
  for (const l of m.loose) l.paint(ctx, m.by, way);
  if (m.followed) {
    const { lines, added, junctions, shifted } = m.followed;
    ctx.strokeStyle = ctx.fillStyle = ink.found;
    ctx.lineCap = "round";
    for (const [bus, all] of [[false, [...lines.filter((l) => l.from.kind !== "bus"), ...added.filter((l) => !l.bus)]], [true, [...lines.filter((l) => l.from.kind === "bus"), ...added.filter((l) => l.bus)]]] as const) {
      ctx.lineWidth = Math.max(bus ? 0.3 : 0.15, 2 * pixel);
      ctx.beginPath();
      for (const { ends: [a, b] } of all) ctx.moveTo(...a), ctx.lineTo(...b);
      ctx.stroke();
    }
    for (const [x, y] of junctions) ctx.beginPath(), ctx.arc(x, y, 0.45, 0, 2 * Math.PI), ctx.fill();
    for (const { from, by } of shifted) new Loose(m.doc, [from], [], pane.view.flipped).paint(ctx, by, way);
  }
  if (m.to) mark(ctx, pixel, m.to);
}
