import { rad, rotate } from "./model.js";
import { layoutText, linesOf } from "./stroke-font.js";
export const defaultHidden = (l) =>
  l === "B.SilkS" || /Mask|Paste|Fab|CrtYd|Courtyard|User/.test(l);
// Imported text has a pen width and uses KiCad's stroke font. Fall back to a
// browser font for outline fonts and scripts outside the glyph table.
const layouts = new WeakMap();
export function lettering(i) {
  if (i.str === undefined || !i.pen || i.face) return null;
  if (layouts.get(i)?.str !== i.str)
    layouts.set(i, { str: i.str, layout: layoutText(i) });
  return layouts.get(i).layout;
}
// Write a line in a browser font, with a bar over ~{names}.
function writeLine(ctx, line, y) {
  let plain = "";
  const bars = [];
  for (const [, mark, inside, rest] of line.matchAll(
    /([~^_])\{([^{}]*)\}|([^])/g,
  )) {
    const from = plain.length;
    plain += inside ?? rest;
    if (mark === "~") bars.push([from, plain.length]);
  }
  ctx.fillText(plain, 0, y);
  if (!bars.length) return;
  const width = (end) => ctx.measureText(plain.slice(0, end)).width,
    start = { left: 0, right: -1 }[ctx.textAlign] ?? -0.5;
  for (const [from, to] of bars)
    ctx.fillRect(
      start * width(plain.length) + width(from),
      y - 60,
      width(to) - width(from),
      8,
    );
}
export function writeText(ctx, i, ink) {
  ctx.save();
  ctx.translate(i.x, i.y);
  ctx.rotate((i.angle || 0) * rad);
  if (i.mirror) ctx.scale(-1, 1);
  ctx.fillStyle = ink;
  ctx.textAlign = i.align || "center";
  ctx.textBaseline = "middle";
  ctx.scale(i.size * 0.012, i.size * 0.013);
  ctx.font =
    (i.italic ? "italic " : "") +
    (i.bold ? "800" : "500") +
    " 100px " +
    (i.face ? JSON.stringify(i.face) + ", " : "") +
    "system-ui, sans-serif";
  const lines = linesOf(i.str),
    shift = { top: 0, bottom: 1 - lines.length }[i.valign];
  lines.forEach((line, n) =>
    writeLine(
      ctx,
      line,
      (n + (shift ?? (1 - lines.length) / 2)) * 125 +
        ({ top: 45, bottom: -45 }[i.valign] || 0),
    ),
  );
  ctx.restore();
}
export function onText(i, [x, y]) {
  const box = lettering(i)?.box;
  if (!box)
    return (
      Math.abs(i.y - y) < i.size * 0.65 &&
      Math.abs(i.x - x) < i.str.length * i.size * 0.36
    );
  let [u, v] = rotate([x - i.x, y - i.y], -i.angle || 0);
  if (i.mirror) u = -u;
  return Math.abs(u - box.x) < box.w / 2 && Math.abs(v - box.y) < box.h / 2;
}
