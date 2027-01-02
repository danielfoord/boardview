// Drawing wires and buses with clicks: where one begins, turns and ends, and what shows of it before. And the marks on pins that stay
// open. It knows no page.
import { type Act, junction, removing, wire } from "./acts.ts";
import { isLine, type Spot, type Wiring, wiringOf } from "./follow.ts";
import type { Desk, Drawing } from "./mover.ts";
import type { Drag, Pointer } from "./pane.ts";
import { piecesOf } from "./select.ts";
import { type Snapped, snapped } from "./snap.ts";
import type { Doc, Point } from "./types.ts";
import { arrives, type Bend, BENDS, clash, crossAt, crossesFor, type Drawn, drawn, wayTo } from "./wires.ts";

export type WireDesk<T, P extends Drawing> = Pick<Desk<T, P>, "front" | "selected" | "canEdit" | "isOld" | "grid" | "hidden" | "act" | "notice" | "point">;

/** What shows of a wire that isn't there yet. */
export interface Sketch {
  way: Point[];
  to: Snapped;
  /** Where it will have a dot. */
  dots: Point[];
  /** The names of nets that it would make one. */
  clash: string[];
  /** A click ends it here. */
  ends: boolean;
}

interface Begun<T, P> {
  tab: T;
  pane: P;
  path: string;
  /** Where it begins, and then what each click has added. */
  legs: Point[][];
}

export class Drawer<T, P extends Drawing> {
  bend: Bend = "square";
  /** It draws buses. */
  bus = false;
  private desk: WireDesk<T, P>;
  private now: Begun<T, P> | null = null;
  /** Where the pointer is. */
  private over: { pane: P; to: Snapped } | null = null;
  /** The corner is on the other side. */
  private other = false;
  private known: { doc: Doc; wiring: Wiring } | null = null;
  private sketched: { doc: Doc; sketch: Sketch } | null = null;

  constructor(desk: WireDesk<T, P>) {
    this.desk = desk;
  }

  private wiring(doc: Doc): Wiring {
    if (this.known?.doc !== doc) this.known = { doc, wiring: wiringOf(doc) };
    return this.known.wiring;
  }
  /** The one that was begun in this drawing. It goes on after an edit, but not on another sheet. */
  private begun(pane?: P): Begun<T, P> | null {
    const { now } = this;
    if (now && (now.tab !== this.desk.front() || now.pane.doc?.path !== now.path)) this.drop();
    return this.now && (!pane || this.now.pane === pane) ? this.now : null;
  }
  private at(pane: P, p: Pointer): Snapped {
    return snapped(pane.doc!, p, this.desk.grid(pane.doc!), this.desk.hidden(pane.doc!));
  }

  /** From the last corner to a place. It leaves a pin the way that the pin points, and arrives at one the same way. */
  private leg(doc: Doc, { legs }: Begun<T, P>, to: Point): Point[] {
    const from = legs.at(-1)!.at(-1)!, out = (p: Point) => this.wiring(doc).at(p).spots.find((s): s is Spot & { out: Point } => !isLine(s) && !!s.out)?.out;
    const isLevel = ([x, y]: Point) => Math.abs(x) > Math.abs(y), long = isLevel([to[0] - from[0], to[1] - from[1]]) || Math.abs(to[0] - from[0]) === Math.abs(to[1] - from[1]);
    const first = legs.length === 1 ? out(from) : undefined, last = first ? undefined : out(to);
    // With a slant only the longer side has a straight piece, at the one end or at the other.
    const other = first ? this.bend === "square" && isLevel(first) !== long : last ? isLevel(last) === long : false;
    return wayTo(from, to, this.bend, other !== this.other);
  }

  hover(pane: P, p: Pointer | null): void {
    this.over = p && pane.doc ? { pane, to: this.at(pane, p) } : null;
    this.changed(pane);
  }
  private changed(pane: P): void {
    this.sketched = null;
    const begun = this.begun(pane);
    if (this.over) this.desk.point(this.over.to.at, begun?.legs.at(-1)!.at(-1) ?? this.over.to.at);
    pane.draw();
  }

  /** Begins a wire, gives it a corner, or ends it where there is something to connect it to. `double` is the second of two quick ones. */
  click(pane: P, p: Pointer, double = false): Promise<void> {
    const { doc } = pane, now = this.begun(pane), done = Promise.resolve();
    if (!doc || !this.can(doc)) return done;
    this.over = { pane, to: this.at(pane, p) };
    const { at } = this.over.to;
    if (!now) {
      // The first of them has ended one.
      if (!double) this.now = { tab: this.desk.front(), pane, path: doc.path, legs: [[at]] }, this.changed(pane);
      return done;
    }
    const leg = this.leg(doc, now, at);
    if (leg.length) now.legs.push(leg);
    this.other = false;
    if ((!leg.length || double) && now.legs.length > 1) return this.finish();
    if (leg.length && arrives(this.wiring(doc), at, this.bus)) return this.finish();
    return this.changed(pane), done;
  }

  private can(doc: Doc | null): boolean {
    if (!doc?.schematic || !this.desk.canEdit()) return false;
    if (this.desk.isOld()) return this.desk.notice("This is the version on the disk. Go back to yours to change something."), false;
    return true;
  }

  /** From where the button goes down to where it is let go. It goes on with clicks if there is nothing to connect it to. */
  dragging(pane: P, from: Pointer): Drag | null {
    if (this.begun(pane)) return null;
    void this.click(pane, from);
    return this.begun(pane) && { move: (p) => this.hover(pane, p), end: (p) => void this.click(pane, p), cancel: () => void this.drop() };
  }
  /** Ends it where the pointer is. Whether there was one. */
  endHere(): boolean {
    const now = this.begun();
    if (!now) return false;
    if (this.over?.pane === now.pane) now.legs.push(this.leg(now.pane.doc!, now, this.over.to.at));
    void this.finish();
    return true;
  }

  /** A click with a no-connect mark: on a pin, or on one that is there to take it away. */
  mark(pane: P, p: Pointer): Promise<void> {
    const { doc } = pane;
    if (!doc || !this.can(doc)) return Promise.resolve();
    const acts = crossAt(this.wiring(doc), this.at(pane, p).at);
    if (typeof acts === "string") return this.desk.notice(acts), Promise.resolve();
    return this.desk.act(this.desk.front(), acts.some((a) => "add" in a) ? "Mark a Pin as Not Connected" : "Remove a No-Connect Mark", doc.file, acts);
  }
  /** Marks all pins of the selected parts that nothing is connected to. */
  markUnused(): Promise<void> {
    const { pane, selection } = this.desk.selected(), { doc } = pane, done = Promise.resolve();
    if (!doc || !this.can(doc)) return done;
    const parts = piecesOf(doc, selection).filter((p) => p.kind === "symbol"), acts = crossesFor(this.wiring(doc), parts);
    if (!parts.length) return this.desk.notice("Select the parts with the pins that stay open."), done;
    if (!acts.length) return this.desk.notice("Nothing is left to mark: all of their pins are connected, or have a mark."), done;
    return this.desk.act(this.desk.front(), "Mark Unused Pins as Not Connected", doc.file, acts);
  }

  /** Has the app draw what there is of it. */
  finish(): Promise<void> {
    const now = this.begun();
    if (!now) return Promise.resolve();
    const doc = now.pane.doc!, made = drawn(this.wiring(doc), now.legs.flat(), this.bus);
    this.drop();
    return made.lines.length ? this.desk.act(now.tab, `Draw a ${this.bus ? "Bus" : "Wire"}`, doc.file, actsOf(made)) : Promise.resolve();
  }

  /** Takes the last corner back, and in the end the beginning. Whether there was something. */
  back(): boolean {
    const now = this.begun();
    if (!now) return false;
    now.legs.pop();
    if (!now.legs.length) return this.drop();
    this.changed(now.pane);
    return true;
  }
  /** Whether there was something. */
  drop(): boolean {
    const { now } = this;
    [this.now, this.sketched, this.other] = [null, null, false];
    now?.pane.draw();
    return now !== null;
  }
  isDrawing(): boolean {
    return this.begun() !== null;
  }

  /** Has the corner on the other side. */
  switchSide(): void {
    this.other = !this.other;
    if (this.now) this.changed(this.now.pane);
  }
  switchBend(): Bend {
    this.bend = BENDS[(BENDS.indexOf(this.bend) + 1) % BENDS.length]!;
    if (this.now) this.changed(this.now.pane);
    return this.bend;
  }

  /** What to draw over a drawing. */
  sketch(pane: P): Sketch | null {
    const { doc } = pane, { over } = this;
    if (!doc || over?.pane !== pane) return null;
    if (this.sketched?.doc === doc) return this.sketched.sketch;
    const now = this.begun(pane), wiring = this.wiring(doc), { to } = over, ends = arrives(wiring, to.at, this.bus);
    let sketch: Sketch = { way: [], to, dots: [], clash: [], ends };
    if (now) {
      const way = [...now.legs.flat(), ...this.leg(doc, now, to.at)], made = drawn(wiring, way, this.bus);
      sketch = { way, to, dots: made.dots, clash: clash(wiring, made.after), ends };
    }
    this.sketched = { doc, sketch };
    return sketch;
  }
}

export const actsOf = ({ lines, dots, removed }: Drawn): Act[] => [
  ...(removed.length ? removing(removed) : []),
  { add: { pieces: [...lines.map((l) => wire(l.ends, l.bus)), ...dots.map(junction)] } },
];
