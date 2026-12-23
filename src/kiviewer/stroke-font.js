import { glyphRuns } from "./newstroke.js";

// Lay out text as KiCad does: the same stroke glyphs, spacing and anchors.
// Ratios are relative to the text height and were measured from KiCad 10 plots.
const UNIT = 1 / 21;
const BASELINE = 8; // glyph units below the glyph origin
const LINE_PITCH = 1.61;
const ITALIC = 1 / 8;

let table;
function glyph(code) {
  if (!table) {
    table = new Map();
    for (const [start, run] of glyphRuns)
      run.split("!").forEach((g, i) => table.set(start + i, g));
  }
  return table.get(code);
}

// Decode the escapes KiCad uses for characters reserved in names.
const reserved = {
  slash: "/",
  backslash: "\\",
  lt: "<",
  gt: ">",
  colon: ":",
  dblquote: '"',
  quote: "'",
  brace: "{",
  bar: "|",
  space: " ",
  tab: "\t",
  return: "\n",
};
export const decodeName = (s) =>
  s.replace(/([~^_$]?)\{(\w+)\}/g, (all, mark, key) =>
    mark ? all : (reserved[key] ?? all),
  );

// Split ~{overbar}, ^{superscript} and _{subscript} into styled runs.
function markup(str) {
  const runs = [];
  function read(i, style, nested) {
    let part = "";
    const flush = () => {
      if (part) runs.push({ ...style, str: part });
      part = "";
    };
    let depth = 0;
    for (; i < str.length; i++) {
      const c = str[i];
      if (nested && c === "}" && !depth) {
        flush();
        return i;
      }
      if ("~^_".includes(c) && str[i + 1] === "{" && closes(i + 1)) {
        flush();
        const inner =
          c === "~"
            ? { ...style, bar: {} }
            : { ...style, scale: 0.8, shift: c === "^" ? -0.28 : 0.12 };
        i = read(i + 2, inner, true);
        continue;
      }
      if (c === "{") depth++;
      if (c === "}") depth--;
      part += c;
    }
    flush();
    return i;
  }
  function closes(i) {
    for (let depth = 0; i < str.length; i++) {
      if (str[i] === "{") depth++;
      if (str[i] === "}" && !--depth) return true;
    }
    return false;
  }
  read(0, { scale: 1, shift: 0 }, false);
  return runs;
}

// Returns strokes around the origin of the line, or null if a glyph is missing.
function layoutLine(str, width, height, italic) {
  const strokes = [],
    bars = new Map();
  let x = 0;
  for (const run of markup(str)) {
    const w = width * run.scale,
      h = height * run.scale,
      base = BASELINE * UNIT * height + run.shift * height,
      from = x;
    for (const char of run.str) {
      if (char === "\t") {
        const tab = 4 * 16 * UNIT * width;
        x = (Math.floor(x / tab) + 1) * tab;
        continue;
      }
      const g = glyph(char.codePointAt(0));
      if (!g) return null;
      const left = g.charCodeAt(0);
      let stroke = [];
      for (let i = 2; i < g.length; i += 2) {
        if (g[i] === " ") {
          strokes.push(stroke);
          stroke = [];
          continue;
        }
        const up = (BASELINE - (g.charCodeAt(i + 1) - 82)) * UNIT * h;
        stroke.push([
          x + (g.charCodeAt(i) - left) * UNIT * w + (italic ? up * ITALIC : 0),
          base - up,
        ]);
      }
      if (stroke.length) strokes.push(stroke);
      x += (g.charCodeAt(1) - left) * UNIT * w;
    }
    if (run.bar) {
      const bar = bars.get(run.bar) || { from, height };
      bars.set(run.bar, { ...bar, to: x });
    }
  }
  for (const { from, to } of bars.values()) {
    const y = (BASELINE * UNIT - 1.23) * height,
      lean = italic ? 1.23 * height * ITALIC : 0,
      trim = 0.1 * width;
    strokes.push([
      [from + trim + lean, y],
      [to - trim + lean, y],
    ]);
  }
  return { strokes, width: x };
}

// A trailing line break does not add a line.
export const linesOf = (str) => decodeName(str).replace(/\n$/, "").split("\n");

const sides = { left: 1, top: 1, center: 0, right: -1, bottom: -1 };

// Text items carry: str, size (height), wide (width, if different), pen,
// italic, align, valign and drop, a shift along the text's own vertical axis.
export function layoutText(item) {
  const height = item.size,
    width = item.wide || height,
    pen = item.pen,
    lines = [],
    parts = linesOf(item.str);
  for (const part of parts) {
    const line = layoutLine(part, width, height, item.italic);
    if (!line) return null;
    lines.push(line);
  }
  const pitch = LINE_PITCH * height,
    block = ((lines.length - 1) / 2) * pitch,
    h = sides[item.align] ?? 0,
    v = sides[item.valign] ?? 0;
  const middle = 0.03405 * height - 0.052 * pen + (item.drop || 0);
  const strokes = [];
  let left = Infinity,
    right = -Infinity;
  lines.forEach((line, i) => {
    const x = ((h - 1) / 2) * line.width + h * 0.6577 * pen;
    const y = middle + v * (0.585 * height + block) + i * pitch - block;
    left = Math.min(left, x);
    right = Math.max(right, x + line.width);
    for (const s of line.strokes)
      strokes.push(s.map(([a, b]) => [a + x, b + y]));
  });
  const center = middle + v * (0.585 * height + block);
  return {
    strokes,
    box: {
      x: (left + right) / 2,
      y: center - 0.09 * height,
      w: right - left,
      h: 1.2 * height + 2 * block,
    },
  };
}

// Width of the longest line. Text with unknown glyphs is estimated.
export function textWidth(item) {
  return Math.max(
    ...linesOf(item.str).map(
      (s) =>
        layoutLine(s, item.wide || item.size, item.size)?.width ??
        s.length * item.size,
    ),
  );
}
