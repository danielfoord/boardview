// Text in boxes, and the tables that are made of them. Boards and schematics have both.
import { textWidth } from "./kiviewer/stroke-font.js";
import { rad } from "./kiviewer/model.js";
import type { Item, Point } from "./types.ts";

export interface Margins {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** The corners of a box from the text's own top left, clockwise. `angle` is the text's, clockwise in degrees. */
export function cornersFrom(points: Point[], angle: number): Point[] {
  const c = Math.cos(angle * rad), s = Math.sin(angle * rad);
  const along = ([x, y]: Point) => x * c + y * s, down = ([x, y]: Point) => y * c - x * s;
  const best = (of: (p: Point) => number) => points.reduce((a, b) => (of(b) > of(a) + 1e-9 ? b : a));
  return [best((p) => -along(p) - down(p)), best((p) => along(p) - down(p)), best((p) => along(p) + down(p)), best((p) => down(p) - along(p))];
}

const middle = (...points: Point[]): Point => [0, 1].map((k) => points.reduce((sum, p) => sum + p[k]!, 0) / points.length) as Point;

/** Where text starts in its box, and the room it has before it goes on in the next line. */
export function inBox(text: Item, points: Point[], margins: Margins, pen: number): Item {
  const angle = text.angle ?? 0, corners = cornersFrom(points, angle), [a, b, c, d] = corners as [Point, Point, Point, Point];
  // Text that is turned over starts at the other side.
  const align = text.mirror ? ({ left: "right", right: "left" }[text.align!] ?? text.align) : text.align;
  const left = align === "left", right = align === "right", top = text.valign === "top", bottom = text.valign === "bottom";
  const at = left ? (top ? [a] : bottom ? [d] : [a, d]) : right ? (top ? [b] : bottom ? [c] : [b, c]) : top ? [a, b] : bottom ? [d, c] : corners;
  const [x, y] = middle(...at);
  const u = left ? margins.left : right ? -margins.right : 0, v = top ? margins.top : bottom ? -margins.bottom : 0;
  const cos = Math.cos(angle * rad), sin = Math.sin(angle * rad);
  const level = Math.abs(sin) < 1e-6, taken = level ? margins.left + margins.right : margins.top + margins.bottom;
  return { ...text, x: x + u * cos - v * sin, y: y + u * sin + v * cos, room: Math.hypot(b[0] - a[0], b[1] - a[1]) - taken - pen };
}

/** Breaks lines between words, where they get longer than the room there is. */
export function wrap(text: Item, str: string): string {
  const lines: string[] = [];
  for (const paragraph of str.split("\n")) {
    let line = "";
    for (const word of paragraph.split(" ")) {
      const longer = line ? `${line} ${word}` : word;
      if (line && textWidth({ ...text, str: longer }) > text.room!) {
        lines.push(line);
        line = word;
      } else line = longer;
    }
    lines.push(line);
  }
  return lines.join("\n");
}

export interface Stroke {
  width: number;
  dash?: number[];
}
export interface Cell {
  text: string;
  /** From the text's own top left, clockwise. */
  corners: Point[];
  /** Columns and rows it covers. None: another cell covers this one. */
  span: [columns: number, rows: number];
}
export interface Rules {
  columns: number;
  outside: boolean;
  /** A line in the border's style under and in the first row. */
  header: boolean;
  betweenRows: boolean;
  betweenColumns: boolean;
  border: Stroke;
  separators: Stroke;
}

/** The lines of a table. */
export function tableLines(cells: Cell[], rules: Rules): { points: Point[]; stroke: Stroke }[] {
  const { columns } = rules, rows = Math.floor(cells.length / columns), lines: { points: Point[]; stroke: Stroke }[] = [];
  if (!rows) return lines;
  const add = (stroke: Stroke, ...points: Point[]) => stroke.width >= 0 && lines.push({ points, stroke });
  const cell = (row: number, column: number) => cells[row * columns + column]!;
  for (let row = 0; row < rows; row++)
    for (let column = 0; column < columns; column++) {
      const { corners, span } = cell(row, column), [, b, c, d] = corners as [Point, Point, Point, Point];
      const heading = row === 0 && rules.header, stroke = heading ? rules.border : rules.separators;
      if ((heading || rules.betweenColumns) && column < columns - 1 && span[0] && column + span[0] !== columns) add(stroke, b, c);
      if ((heading || rules.betweenRows) && row < rows - 1 && span[1] && row + span[1] !== rows) add(stroke, c, d);
    }
  if (rules.outside) {
    const [a, b, c, d] = [cell(0, 0).corners[0]!, cell(0, columns - 1).corners[1]!, cell(rows - 1, columns - 1).corners[2]!, cell(rows - 1, 0).corners[3]!];
    for (const side of [[a, b], [b, c], [c, d], [d, a]] as [Point, Point][]) add(rules.border, ...side);
  }
  return lines;
}

/** The text of a cell, with what it says about its own place and about other cells: ${ROW}, ${COL}, ${ADDR}, ${CELL("A0")}. */
export function cellText(cells: { text: string }[], columns: number, index: number, depth = 0): string {
  const row = Math.floor(index / columns), column = index % columns;
  return cells[index]!.text.replace(/\$\{(ROW|COL|ADDR|CELL\(\s*(?:"([A-Za-z])(\d+)"|(\d+)\s*,\s*(\d+))\s*\))\}/g, (all, name, letter, number, r, c) => {
    if (name === "ROW") return String(row);
    if (name === "COL") return String(column);
    if (name === "ADDR") return String.fromCharCode(65 + column) + row;
    const at = letter ? [Number(number), letter.toUpperCase().charCodeAt(0) - 65] : [Number(r), Number(c)];
    const other = at[0]! * columns + at[1]!;
    return depth < 10 && at[1]! < columns && other < cells.length ? cellText(cells, columns, other, depth + 1) : all;
  });
}
