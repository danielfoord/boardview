// Finds what is near a place without going through everything.
import type { Box4 } from "./outline.ts";

/** In millimetres: no cells are smaller. */
const SMALLEST = 0.5;

/** Each thing is in cells of about its own size, so that it is in four of them at most. */
export class Near<T> {
  private levels = new Map<number, Map<number, { box: Box4; what: T }[]>>();

  add(box: Box4, what: T): void {
    const level = levelOf(box);
    let cells = this.levels.get(level);
    if (!cells) this.levels.set(level, (cells = new Map()));
    for (const key of keys(level, box)) {
      const cell = cells.get(key);
      if (cell) cell.push({ box, what });
      else cells.set(key, [{ box, what }]);
    }
  }

  /** With the box that it was added with. */
  remove(box: Box4, what: T): void {
    const level = levelOf(box), cells = this.levels.get(level);
    for (const key of cells ? keys(level, box) : []) {
      const left = cells!.get(key)?.filter((c) => c.what !== what);
      if (left?.length) cells!.set(key, left);
      else cells!.delete(key);
    }
  }

  /** Those whose boxes meet this one. */
  at([left, top, right, bottom]: Box4): Set<T> {
    const found = new Set<T>();
    const look = (cell: { box: Box4; what: T }[] | undefined) => cell?.forEach(({ box, what }) => box[0] <= right && box[2] >= left && box[1] <= bottom && box[3] >= top && found.add(what));
    for (const [level, cells] of this.levels) {
      // A box over the whole board has more cells than there are with something in them.
      if (((right - left) * (bottom - top)) / 4 ** level > cells.size) cells.forEach(look);
      else for (const key of keys(level, [left, top, right, bottom])) look(cells.get(key));
    }
    return found;
  }
}

const levelOf = (box: Box4) => Math.ceil(Math.log2(Math.max(box[2] - box[0], box[3] - box[1], SMALLEST)));

/** More cells than there can be in a row. */
const ROW = 2 ** 24;

function* keys(level: number, box: Box4): Generator<number> {
  const size = 2 ** level, [left, top, right, bottom] = box.map((v) => Math.floor(v / size)) as Box4;
  for (let x = left; x <= right; x++) for (let y = top; y <= bottom; y++) yield x * ROW + y;
}
