// Moving, turning, mirroring and deleting what is selected, and what hangs on the pointer to be pasted or placed. It
// says what the app has to do once something is put down. It knows no page: what it needs of the window is a `Desk`.
import { type Act, junction, placing, removing } from "./acts.ts";
import { type Changes, contacts, copyOf, cornerAt, dotsFor, follow, followCorner, type Followed, placed, spare, type Wiring, wiringOf } from "./follow.ts";
import { anchorAt, type Grid, onGrid } from "./grid.ts";
import { called } from "./kinds.ts";
import { outlines, reach } from "./outline.ts";
import type { Drag, Pointer } from "./pane.ts";
import { Loose } from "./scene.ts";
import { piecesOf, thing } from "./select.ts";
import { type Snapped, snapped } from "./snap.ts";
import { elsewhere, type Step, through, tidy } from "./steps.ts";
import type { Doc, Piece, Point, Selection } from "./types.ts";
import { clash, freeSide } from "./wires.ts";

/** A drawing in the window. */
export interface Drawing {
  readonly doc: Doc | null;
  readonly view: { readonly x: number; readonly y: number; readonly flipped: boolean };
  /** Where the pointer is, if it is over it. */
  readonly over: Pointer | null;
  /** Has the picture be without them. */
  take(gone: ReadonlySet<Piece>): void;
  draw(): void;
}

/** The window, as far as this goes. `T` is a tab, which is only ever compared with another one and handed back. */
export interface Desk<T, P extends Drawing> {
  /** The tab in front. */
  front(): T;
  selected(): { pane: P; selection: Selection };
  select(what: Selection, pane: P): void;
  canEdit(): boolean;
  /** The version on the disk shows, which isn't the one that is edited. */
  isOld(): boolean;
  grid(doc: Doc): Grid;
  hidden(doc: Doc): ReadonlySet<string>;
  /** Has the app do it. The drawing has it then, unless that went wrong, which the app has said. */
  act(tab: T, name: string, file: string, acts: Act[]): Promise<void>;
  notice(text: string, tab?: T): void;
  /** What the pointer does, and nothing once that has ended. */
  doing(...what: [name: string, hint: string] | []): void;
  /** Something hangs on the pointer. */
  carries(on: boolean): void;
  point(at: Point, from: Point): void;
  /** Something to be pasted is taken up, or with null let go. */
  pasting(pieces: ReadonlySet<Piece> | null, verb?: Verb, copies?: readonly Copy[]): void;
}

/** What is pasted: each copy as the app made it ready, and where it goes before all are moved together. */
export interface Copy {
  text: string;
  doc: Doc;
  steps: Step[];
  /** What to call it, if its kind and its reference don't say enough. */
  name?: string;
  /** It turns away from the wire or the pin that it is put on, or stands across it, until the user turns it. */
  faces?: "away" | "across";
  /** Where it is held. */
  grip?: Point;
}
export type Verb = "Paste" | "Place";
/** What hangs on the pointer next, once something was placed. Null if that was all. */
export type Next = (placed: Piece[]) => Promise<Copy[] | null>;

/** What was typed for a thing. */
export interface Place {
  x?: number;
  y?: number;
  angle?: number;
  back?: boolean;
  width?: number;
}

interface Moving<T, P> {
  tab: T;
  pane: P;
  doc: Doc;
  pieces: ReadonlySet<Piece>;
  /** The place on it that is put on others, where it was before. */
  grip: Point;
  /** From there to the pointer. */
  off: Point;
  /** Turns and mirrors, before it is moved. */
  steps: Step[];
  /** The user has turned it. */
  byHand: boolean;
  by: Point;
  to: Snapped | null;
  /** The wires come along. */
  wires: boolean;
  wiring: Wiring | null;
  /** What becomes of the wires, once that is known for where it is now. */
  followed: Changes | Followed | null;
  /** It is a corner of wires, and nothing by itself. */
  corner: boolean;
  /** The names of nets that it would make one. */
  clash: string[];
  loose: Loose[];
  /** It isn't on the drawing yet. `pieces` are those of the first. */
  copies: Copy[] | null;
  verb: Verb;
  /** Placing goes on with another one. */
  next: Next | null;
  /** What was placed last, and where. */
  placed: string[];
  before: Point | null;
  /** What the pointer did while the app was at work on the last one. With `over` it doesn't go on. */
  meanwhile: { at: Pointer | null; click: boolean; over: boolean };
  /** Where it connects to what stays. */
  touching: Point[];
  /** What the picture is without. */
  taken: ReadonlySet<Piece>;
  /** Puts it down a moment after the last arrow key. */
  later: Timer | null;
  /** Until the app has done it. */
  done: Promise<void> | null;
}
type Timer = ReturnType<typeof setTimeout>;
/** What to draw over a drawing. */
export type Picture = Readonly<Pick<Moving<unknown, unknown>, "doc" | "grip" | "by" | "to" | "loose" | "followed" | "touching" | "clash">>;

/** It only follows wires while it moves if that takes less than this, in milliseconds. Otherwise it does once it rests. */
const QUICK = 12;
const REST = 60;
/** After the last arrow key. */
export const NUDGED = 500;

const plus = (a: Point, b: Point): Point => [tidy(a[0] + b[0]), tidy(a[1] + b[1])];
const minus = (a: Point, b: Point): Point => [tidy(a[0] - b[0]), tidy(a[1] - b[1])];
const same = (a: Point, b: Point) => a[0] === b[0] && a[1] === b[1];

const wayOf = (m: Moving<unknown, unknown>): Step[] => [...m.steps, { move: m.by }];
const placeOf = (m: Moving<unknown, unknown>): Point => plus(m.grip, m.by);
/** Whether it is where the one before was put, and the pointer hasn't moved on yet. */
const isThere = (m: Moving<unknown, unknown>) => !!m.before && same(placeOf(m), m.before);
const isChanged = (m: Moving<unknown, unknown>) => m.copies !== null || m.steps.length > 0 || !same(m.by, [0, 0]);
/** What a copy is called. */
const nameOf = (m: Moving<unknown, unknown>): string => m.copies?.[0]?.name ?? called([...m.pieces]);
const verbOf = (steps: Step[]) => (steps.some((s) => "move" in s) ? "Move" : steps.every((s) => "turn" in s) ? "Turn" : "Mirror");

/** As it is drawn over the picture, turned and mirrored but not moved. */
const looseOf = ({ doc, copies, steps, pane }: Moving<unknown, Drawing>, pieces: Iterable<Piece>) =>
  copies ? copies.map((c) => new Loose(c.doc, c.doc.pieces.values(), [...c.steps, ...steps], pane.view.flipped)) : [new Loose(doc, pieces, steps, pane.view.flipped)];

/** What becomes of the wires, for where it is now. */
function followed(m: Moving<unknown, unknown>): Changes | Followed {
  const nothing = (moved: Iterable<Piece>): Changes => ({ moved: new Set(moved), shifted: [], lines: [], removed: [], added: [], junctions: [] });
  if (m.copies) return (m.followed ??= nothing([]));
  if (m.corner) return (m.followed ??= followCorner(m.wiring!, m.grip, through(wayOf(m))));
  return (m.followed ??= m.wiring ? follow(m.wiring, m.pieces, through(wayOf(m)), m.wires) : nothing(m.pieces));
}

/** How everything is once it is put down. */
function afterwards(m: Moving<unknown, unknown>): Wiring | null {
  const now = followed(m);
  if (!m.copies) return "after" in now ? now.after : null;
  const after = copyOf(m.wiring!);
  for (const c of m.copies) for (const t of placed(c.doc.pieces.values(), through([...c.steps, ...wayOf(m)]))) after.add(t);
  return after;
}

/** What takes a thing to what was typed. */
function stepsTo({ at, angle = 0, mirrored }: Piece, to: Place): Step[] {
  const by = to.angle === undefined ? 0 : (to.angle - angle) * (mirrored ? -1 : 1), move = minus([to.x ?? at![0], to.y ?? at![1]], at!);
  return [
    ...(by % 360 ? [{ turn: { about: at!, by } }] : []),
    ...(to.back === undefined ? [] : [{ mirror: { about: at!, down: false } }]),
    ...(same(move, [0, 0]) ? [] : [{ move }]),
  ];
}

export class Mover<T, P extends Drawing> {
  private desk: Desk<T, P>;
  private now: Moving<T, P> | null = null;
  private slow = false;
  private resting: Timer | undefined;

  constructor(desk: Desk<T, P>) {
    this.desk = desk;
  }

  /** What is selected, in the drawing it was selected in. */
  chosen(): { pane: P; pieces: Piece[] } {
    const { pane, selection } = this.desk.selected();
    return { pane, pieces: pane.doc ? piecesOf(pane.doc, selection) : [] };
  }

  /** Those that may be changed. Says which are locked. */
  free(pieces: Piece[]): Piece[] {
    if (!this.desk.canEdit() || !pieces.length) return [];
    if (this.desk.isOld()) return this.desk.notice("This is the version on the disk. Go back to yours to change something."), [];
    const locked = pieces.filter((p) => p.locked), rest = pieces.filter((p) => !p.locked);
    if (locked.length) this.desk.notice(`${called(locked)} ${locked.length > 1 ? "are" : "is"} locked${rest.length ? `, and ${locked.length > 1 ? "stay where they are" : "stays where it is"}` : ""}.`);
    return rest;
  }

  private isHere(m: Moving<T, P>): boolean {
    return m.tab === this.desk.front() && m.pane.doc === m.doc;
  }
  /** The one that is on its way in this drawing. */
  private moving(pane?: P): Moving<T, P> | null {
    const { now } = this;
    if (now && !now.later && !now.done && !this.isHere(now)) this.drop();
    return this.now && !this.now.done && (!pane || this.now.pane === pane) ? this.now : null;
  }
  /** The one that was put down just now, while the next one is made ready. */
  private between(pane?: P): Moving<T, P> | null {
    const { now } = this;
    return now?.done && now.next && !now.meanwhile.over && (!pane || now.pane === pane) ? now : null;
  }
  /** Whether something is held that the next click puts down. */
  holds(pane?: P): boolean {
    return this.moving(pane) !== null || this.between(pane) !== null;
  }
  held(): Piece[] {
    return [...(this.now?.pieces ?? [])];
  }
  /** Where it was taken from. */
  grip(): Point {
    return this.now?.grip ?? [0, 0];
  }
  /** What to draw over a drawing. Nothing where one was just placed: it would cover that, until the pointer moves on. */
  picture(pane: P): Picture | null {
    const m = this.now;
    return m?.pane === pane && m.doc === pane.doc && !isThere(m) ? m : null;
  }

  private drop(): void {
    const m = this.now;
    if (!m) return;
    if (m.copies) this.desk.pasting(null);
    clearTimeout(m.later ?? undefined);
    clearTimeout(this.resting);
    m.pane.take(new Set());
    this.now = null;
    this.desk.doing();
    this.desk.carries(false);
  }

  /** In the middle of several things, on the grid. One by itself turns about the place that KiCad says it has. */
  private middle(doc: Doc, pieces: readonly Piece[]): Point {
    const [only] = pieces;
    if (pieces.length === 1 && only!.at && only!.kind !== "sheet") return only!.at;
    const [left, top, right, bottom] = reach(pieces.flatMap((p) => p.items.flatMap(outlines)));
    return onGrid([(left + right) / 2, (top + bottom) / 2], this.desk.grid(doc));
  }
  /** The size of what is pasted, and of the grid it goes on. */
  room(doc: Doc, pieces: readonly Piece[]): { size: Point; grid: number; first: Point } {
    const [left, top, right, bottom] = reach(pieces.flatMap((p) => p.items.flatMap(outlines)));
    return { size: [right - left, bottom - top], grid: this.desk.grid(doc).size, first: this.middle(doc, pieces) };
  }

  private begin(pane: P, pieces: Piece[], wires: boolean, at: Pointer | null): Moving<T, P> {
    const doc = pane.doc!, set = new Set(pieces), mine = (_: unknown, p: Piece) => set.has(p);
    // Where the pointer holds it, if that is a pin or an end. Else the place that it has in the file.
    const close = at && anchorAt(doc, at.at, at.reach, mine), only = pieces.length === 1 ? pieces[0]!.at : undefined;
    const grip = close?.at ?? only ?? (at && anchorAt(doc, at.at, Infinity, mine)?.at) ?? pieces[0]!.at ?? this.middle(doc, pieces);
    this.desk.carries(true);
    return (this.now = {
      tab: this.desk.front(), pane, doc, pieces: set, grip, off: at ? minus(at.at, grip) : [0, 0], steps: [], by: [0, 0], to: null, wires: wires && doc.schematic,
      wiring: doc.schematic ? wiringOf(doc) : null, followed: null, loose: [new Loose(doc, set, [], pane.view.flipped)], byHand: false, copies: null, verb: "Paste", taken: new Set(), later: null, done: null,
      corner: false, clash: [], next: null, placed: [], before: null, meanwhile: { at: null, click: false, over: false }, touching: [],
    });
  }

  /** Call after it has gone somewhere else. */
  private show(m: Moving<T, P>): void {
    m.followed = null;
    const look = () => {
      if (m !== this.now) return;
      const from = performance.now(), { moved, lines, removed, shifted } = followed(m);
      this.slow = performance.now() - from > QUICK;
      const taken = new Set([...moved, ...removed, ...lines.map((l) => l.from), ...shifted.map((s) => s.from)]);
      if ([...moved].some((p) => !m.taken.has(p))) m.loose = looseOf(m, moved);
      m.pane.take((m.taken = taken));
      const all = m.copies ? m.copies.map((c) => ({ pieces: c.doc.pieces.values(), to: through([...c.steps, ...wayOf(m)]) })) : [{ pieces: moved, to: through(wayOf(m)) }];
      m.touching = m.wiring && !isThere(m) ? all.flatMap((a) => contacts(m.wiring!, a, taken)) : [];
      const after = m.wiring && !isThere(m) ? afterwards(m) : null;
      m.clash = after ? clash(m.wiring!, after) : [];
    };
    clearTimeout(this.resting);
    if (!this.slow || !m.taken.size) look();
    else this.resting = setTimeout(look, REST);
    this.desk.point(placeOf(m), m.grip);
    m.pane.draw();
  }

  private carry(m: Moving<T, P>, p: Pointer): void {
    m.to = snapped(m.doc, { ...p, at: minus(p.at, m.off) }, this.desk.grid(m.doc), this.desk.hidden(m.doc), (from) => !m.pieces.has(from) && !m.taken.has(from));
    m.by = minus(m.to.at, m.grip);
    this.face(m);
    this.show(m);
  }
  /** Turns what hangs there to where there is room. */
  private face(m: Moving<T, P>): void {
    const [only] = m.copies ?? [];
    if (!only?.faces || m.byHand || !m.wiring) return;
    const to = freeSide(m.wiring, placeOf(m), only.faces === "across"), [piece] = only.doc.pieces.values();
    if (to === null) return;
    const by = (to - (piece?.angle ?? 0) + 360) % 360, steps: Step[] = by ? [{ turn: { about: m.grip, by } }] : [];
    if (JSON.stringify(steps) === JSON.stringify(m.steps)) return;
    m.steps = steps;
    m.loose = looseOf(m, []);
  }

  /** Has the app do it. What is drawn over the picture stays until the drawing has it. */
  private put(m: Moving<T, P>): Promise<void> {
    clearTimeout(m.later ?? undefined);
    clearTimeout(this.resting);
    if (!isChanged(m)) return this.drop(), Promise.resolve();
    // The second click of a double click. Nobody wants two in one place.
    if (isThere(m)) return Promise.resolve();
    const steps: Step[] = [...m.steps, ...(same(m.by, [0, 0]) ? [] : [{ move: m.by }])];
    if (m.copies) return this.putCopies(m, m.copies, steps);
    const verb = verbOf(steps), what = m.corner ? "Move a Corner" : `${verb === "Mirror" && !m.doc.schematic ? "Flip" : verb} ${called([...m.pieces])}`;
    return (m.done = this.desk.act(m.tab, what, m.doc.file, placing(followed(m), steps)).finally(() => m === this.now && this.drop()));
  }

  /** Puts what was pasted on the drawing, and selects it. When placing, the next one hangs on the pointer then. */
  private putCopies(m: Moving<T, P>, copies: Copy[], steps: Step[]): Promise<void> {
    const all = copies.map((c) => ({ text: c.text, steps: [...c.steps, ...steps] })), before = new Set(m.doc.pieces.keys());
    const dots = m.wiring ? dotsFor(m.wiring, copies.map((c, n) => ({ pieces: c.doc.pieces.values(), to: through(all[n]!.steps) }))) : [];
    const acts: Act[] = [...all.map((paste) => ({ paste })), ...(dots.length ? [{ add: { pieces: dots.map(junction) } }] : [])];
    const done = this.desk.act(m.tab, `${m.verb} ${nameOf(m)}${copies.length > 1 ? `, ${copies.length} times` : ""}`, m.doc.file, acts);
    return (m.done = done.then(() => this.goOn(m, before)));
  }
  /** Once it is there. */
  private async goOn(m: Moving<T, P>, before: ReadonlySet<string>): Promise<void> {
    const { pane } = m, { doc } = pane, shows = () => m.tab === this.desk.front() && pane.doc === doc && doc?.path === m.doc.path;
    const placed = doc && m === this.now && shows() ? [...doc.pieces.values()].filter((p) => !before.has(p.id)) : [];
    let next: Copy[] | null = null;
    if (placed.length && m.next && !m.meanwhile.over) next = await m.next(placed).catch((e) => (this.desk.notice(String(e), m.tab), null));
    // Something else was begun.
    if (m !== this.now) return;
    if (!next || m.meanwhile.over || !shows()) {
      this.drop();
      if (shows() && placed.length) this.desk.select(placed.map(thing), pane);
      return;
    }
    const goes = this.hang(pane, next, m.meanwhile.at ?? pane.over, m.verb, m.next, m, placed);
    if (m.meanwhile.click) void this.put(goes);
  }

  /** Has copies hang on the pointer, until a click puts them down, and then the next ones. */
  async hold(pane: P, copies: Copy[], at: Pointer | null, verb: Verb = "Paste", next: Next | null = null): Promise<void> {
    await this.settle();
    this.hang(pane, copies, at, verb, next);
  }
  /** `last` is the one before, which was turned as this one will be. */
  private hang(pane: P, copies: Copy[], at: Pointer | null, verb: Verb, next: Next | null, last: Moving<T, P> | null = null, placed: Piece[] = []): Moving<T, P> {
    const of = copies[0]!.doc, pieces = [...of.pieces.values()], only = pieces.length === 1 ? pieces[0]!.at : undefined, about = this.middle(of, pieces);
    const grip = copies[0]!.grip ?? only ?? anchorAt(of, about, Infinity)?.at ?? about;
    const m: Moving<T, P> = (this.now = { ...this.begin(pane, pieces, false, null), copies, verb, grip, next, placed: placed.map((p) => p.id) });
    // What it turns about is where it is held, and that can be another place than that of the one before.
    if (last) [m.before, m.steps, m.byHand] = [placeOf(last), elsewhere(last.steps, minus(grip, last.grip)), last.byHand];
    m.loose = looseOf(m, pieces);
    this.desk.pasting(m.pieces, verb, copies);
    this.sayDoing(m);
    if (at) return this.carry(m, at), m;
    m.by = minus(m.before ?? onGrid([pane.view.x, pane.view.y], this.desk.grid(m.doc)), grip);
    this.show(m);
    return m;
  }
  private sayDoing(m: Moving<T, P>): void {
    this.desk.doing(`${m.verb} ${nameOf(m)}`, m.next ? "Click or Enter places it, and then the next one. Esc ends it" : "Click or Enter puts it down, Esc lets go of it");
  }
  /** Puts copies down at once, where they are. */
  async putAtOnce(pane: P, copies: Copy[]): Promise<void> {
    await this.settle();
    const m = (this.now = { ...this.begin(pane, [...copies[0]!.doc.pieces.values()], false, null), copies });
    m.loose = looseOf(m, []);
    await this.put(m);
  }
  /** What hangs there with other references, or as often as it is wanted. It stays where it is. */
  holdOthers(copies: Copy[]): void {
    const m = this.moving();
    if (!m?.copies) return;
    m.copies = copies;
    m.pieces = new Set(copies[0]!.doc.pieces.values());
    m.loose = looseOf(m, []);
    this.sayDoing(m);
    this.show(m);
  }

  /** Takes up what is selected, or what is under the pointer. The next click puts it down. */
  take(wires: boolean, at: (pane: P) => Pointer | null): void {
    if (this.now) return;
    const { pane, pieces } = this.chosen(), all = this.free(pieces);
    if (!all.length) return;
    // Without a pointer it is held where it is, for the arrow keys.
    this.show(this.begin(pane, all, wires, at(pane)));
    this.desk.doing(`Move ${called(all)}`, "Click or Enter puts it down, Esc leaves it where it was");
  }

  /** Has things go along with the pointer until the button is let go. */
  dragging(pane: P, pieces: Piece[], from: Pointer): Drag | null {
    if (this.now) return null;
    const all = this.free(pieces);
    if (!all.length) return { move: () => {}, end: () => {}, cancel: () => {} };
    const m = this.begin(pane, all, true, from), mine = () => m === this.now;
    this.desk.doing(`Move ${called(all)}`, "Let go to put it down, Esc leaves it where it was");
    return { move: (p) => void (mine() && this.carry(m, p)), end: (p) => void (mine() && !m.done && (this.carry(m, p), this.put(m))), cancel: () => void (mine() && this.drop()) };
  }

  /** Takes hold of a corner or a loose end of a wire, if there is one. `first` is what is on top under the pointer. */
  draggingCorner(pane: P, from: Pointer, first: Piece | undefined): Drag | null {
    const { doc } = pane;
    if (this.now || !doc?.schematic || !this.desk.canEdit() || this.desk.isOld() || !/^(wire|bus)$/.test(first?.kind ?? "")) return null;
    const wiring = wiringOf(doc), corner = cornerAt(wiring, from.at, from.tolerance), lines = corner ? wiring.at(corner).ends.map((l) => l.from!) : [], [line] = lines;
    if (!corner || !line) return null;
    // All that is selected goes together.
    const chosen = piecesOf(doc, this.desk.selected().selection);
    if (chosen.some((p) => lines.includes(p)) && chosen.some((p) => !lines.includes(p))) return null;
    const m = Object.assign(this.begin(pane, [line], true, null), { pieces: new Set<Piece>(), grip: corner, off: minus(from.at, corner), corner: true, loose: [] }), mine = () => m === this.now;
    this.desk.doing("Move a Corner", "Let go to put it down, Esc leaves it where it was");
    return { move: (p) => void (mine() && this.carry(m, p)), end: (p) => void (mine() && !m.done && (this.carry(m, p), this.put(m))), cancel: () => void (mine() && this.drop()) };
  }

  carryTo(pane: P, p: Pointer | null): void {
    const m = this.moving(pane), last = this.between(pane);
    if (last) last.meanwhile.at = p;
    if (m && p && !m.later) this.carry(m, p);
  }
  putDown(pane: P, p: Pointer): void {
    const m = this.moving(pane), last = this.between(pane);
    // It is for the next one, which isn't ready yet.
    if (last) Object.assign(last.meanwhile, { at: p, click: true });
    if (!m) return;
    if (!m.later) this.carry(m, p);
    void this.put(m);
  }
  /** Puts it down where it is. */
  putHere(): void {
    if (this.now && !this.now.done) void this.put(this.now);
  }

  /** Leaves it where it was. Whether there was something. */
  letGo(): boolean {
    const last = this.between(), { now } = this;
    if (last) return (last.meanwhile.over = true);
    if (!now || now.done) return false;
    this.drop();
    // What was placed last can be changed at once.
    if (now.placed.length && this.isHere(now)) this.desk.select(now.placed.flatMap((id) => now.doc.pieces.get(id) ?? []).map(thing), now.pane);
    return true;
  }
  /** For Escape. What the arrow keys moved is there already, so that stays, and can be undone. */
  stepBack(): boolean {
    if (!this.now?.later || this.now.done) return this.letGo();
    void this.put(this.now);
    return true;
  }

  /** Finishes what the arrow keys began, before something else is done. What the pointer holds goes back. */
  async settle(): Promise<void> {
    const { now } = this;
    if (now?.done) {
      now.meanwhile.over = true;
      await now.done;
    } else if (now?.later) await this.put(now);
    else this.drop();
  }

  /** Changes what is selected by one step where it is, or what is held. */
  private async change(step: (about: Point, flipped: boolean) => Step): Promise<void> {
    if (this.between()) await this.now!.done;
    if (this.now?.later || this.now?.done) await this.settle();
    const held = this.moving();
    if (held) {
      held.steps.push(step(held.grip, held.pane.view.flipped));
      held.byHand = true;
      held.loose = looseOf(held, held.taken.size ? followed(held).moved : held.pieces);
      return this.show(held);
    }
    const { pane, pieces } = this.chosen(), all = this.free(pieces);
    if (!all.length) return;
    const m = this.begin(pane, all, false, null);
    m.steps.push(step(this.middle(m.doc, all), pane.view.flipped));
    m.loose = looseOf(m, all);
    this.show(m);
    await this.put(m);
  }
  /** Where a turn or a mirror goes. */
  private isOnSheet(): boolean | undefined {
    return (this.now?.pane ?? this.desk.selected().pane).doc?.schematic;
  }
  /** Against the clock, as it is seen. */
  async turn(by: number): Promise<void> {
    await this.change((about, flipped) => ({ turn: { about, by: flipped ? -by : by } }));
  }
  /** To the other side of the board. */
  async flipOver(): Promise<void> {
    if (this.isOnSheet() === false) await this.change((about) => ({ mirror: { about, down: false } }));
  }
  async mirror(down: boolean): Promise<void> {
    if (this.isOnSheet()) await this.change((about) => ({ mirror: { about, down } }));
  }

  /** By so many steps of the grid. Whether there is something to move. */
  nudge(right: number, down: number): boolean {
    let m = this.now && !this.now.done && this.isHere(this.now) ? this.now : null;
    if (this.now && !m) return true;
    // What the pointer holds waits for a click.
    const waits = !m || m.later !== null;
    if (!m) {
      const { pane, pieces } = this.chosen();
      if (!this.desk.canEdit() || !pieces.length) return false;
      const all = this.free(pieces);
      if (!all.length) return true;
      m = this.begin(pane, all, true, null);
    }
    const mine = m, { size } = this.desk.grid(m.doc);
    m.by = plus(m.by, [(m.pane.view.flipped ? -right : right) * size, down * size]);
    if (waits) {
      clearTimeout(m.later ?? undefined);
      m.later = setTimeout(() => mine === this.now && !mine.done && void this.put(mine), NUDGED);
    }
    this.show(m);
    return true;
  }

  /** Gives things what was typed in the details. */
  async putAt(pane: P, pieces: Piece[], to: Place): Promise<void> {
    await this.settle();
    const all = this.free(pieces), [first] = all, { doc } = pane, tab = this.desk.front();
    if (!first || !doc) return;
    if (to.width !== undefined) return this.desk.act(tab, `Width of ${called(all)}`, doc.file, [{ width: { ids: all.map((p) => p.id), width: to.width } }]);
    const ways = all.map((p) => stepsTo(p, to)), acts: Act[] = all.flatMap((p, n) => (ways[n]!.length ? [{ place: { ids: [p.id], steps: ways[n]! } }] : []));
    if (!acts.length) return;
    // The wires only follow one.
    if (all.length > 1 || !doc.schematic) return this.desk.act(tab, `${to.back !== undefined ? "Flip" : verbOf(ways.flat())} ${called(all)}`, doc.file, acts);
    const m = this.begin(pane, [first], true, null), moved = ways[0]!.find((s) => "move" in s);
    m.steps = ways[0]!.filter((s) => !("move" in s));
    if (moved) m.by = moved.move;
    m.loose = looseOf(m, m.pieces);
    this.show(m);
    await this.put(m);
  }

  async remove(): Promise<void> {
    if (this.now && !this.now.later && !this.now.done) this.drop();
    await this.settle();
    const { pane, pieces } = this.chosen(), all = this.free(pieces), { doc } = pane;
    if (!all.length || !doc) return;
    const tab = this.desk.front(), dots = doc.schematic ? spare(wiringOf(doc), new Set(all)) : [];
    await this.desk.act(tab, `Delete ${called(all)}`, doc.file, removing([...all, ...dots]));
    if (tab === this.desk.front() && pane.doc) this.desk.select(pieces.filter((p) => pane.doc!.pieces.has(p.id)).map(thing), pane);
  }
}
