// Which part hangs on the pointer: the one that was chosen, and after each click the next one. Of a part with several
// units the next one that is free is offered, and another one can be chosen.
import type { Piece, Point } from "./types.ts";
import { nameOf, offered, type Unit } from "./unplaced.ts";

/** A symbol or a footprint from a library. Without a text there are only the units that are missing. */
export interface What {
  text: string;
  /** Of a symbol with several units its name with the library. */
  symbol?: string;
  /** What to call it, if it has no reference. */
  name?: string;
}
/** Which of several hangs on the pointer. */
export interface Choices {
  all: [value: string, name: string][];
  chosen: string;
  choose: (value: string) => void;
}
/** Something to be placed. Without a name it is called by its reference. */
export interface Some {
  text: string;
  name?: string;
  choices?: Choices | null;
  /** It turns away from the wire that it is put on, or stands across it. */
  faces?: "away" | "across" | undefined;
  /** Where it is held, if that is no matter of what is in it. */
  grip?: Point;
}
export interface Parts {
  /** The units that aren't on a sheet. That changes with each that is placed. */
  missing(): Unit[];
  /** As KiCad's text, to paste. */
  textOf(unit: Unit): Promise<string>;
  /** Has another one hang there. */
  change(to: Promise<Some>): void;
}

const key = (u: Unit) => `${u.ref} ${u.unit}`;
const NEW = "new";

export class Series {
  private what: What;
  private parts: Parts;

  constructor(what: What, parts: Parts) {
    this.what = what;
    this.parts = parts;
  }

  private left(): Unit[] {
    return this.what.symbol ? this.parts.missing().filter((u) => u.symbol === this.what.symbol) : [];
  }

  /** A unit, or with null a new part. */
  private async some(unit: Unit | null): Promise<Some> {
    const { text, name } = this.what, all = this.left();
    const choices: Choices | null = all.length + (text ? 1 : 0) < 2 ? null : {
      all: [...all.map((u): [string, string] => [key(u), u.name ? `${nameOf(u)}, ${u.name}` : nameOf(u)]), ...(text ? [[NEW, "A new part"] as [string, string]] : [])],
      chosen: unit ? key(unit) : NEW,
      choose: (value) => this.parts.change(this.some(this.left().find((u) => key(u) === value) ?? null)),
    };
    return { text: unit ? await this.parts.textOf(unit) : text, name, choices };
  }

  /** `unit` is the one to begin with, or else the next one that is free. With null it is a new part. */
  async first(unit?: Unit | null): Promise<Some> {
    return this.some(unit === undefined && this.what.symbol ? offered(this.left(), this.what.symbol) : (unit ?? null));
  }

  /** The one after those that were placed. Null if that was all. */
  async next([placed]: readonly Piece[]): Promise<Some | null> {
    const { symbol, text } = this.what, unit = symbol ? offered(this.left(), symbol, placed?.ref) : null;
    return unit || text ? this.some(unit) : null;
  }
}

/** What a symbol begins with, if the user chose a footprint for it: a unit of a part that has another one doesn't fit, so that is a new part. */
export const beginning = (missing: readonly Unit[], symbol: string, footprint?: string): null | undefined => {
  const next = offered(missing, symbol);
  return footprint && next && next.footprint !== footprint ? null : undefined;
};
