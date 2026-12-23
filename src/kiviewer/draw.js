import { rad, contours, rotate, dist } from "./model.js";
import { layoutText, linesOf } from "./stroke-font.js";
export const palette = {
  "F.Cu": "#2fce97",
  "B.Cu": "#529eff",
  "In1.Cu": "#bb83f5",
  "In2.Cu": "#ed737e",
  "F.SilkS": "#e2f5eb",
  "B.SilkS": "#c49fd9",
  "Edge.Cuts": "#ffcf68",
  "F.Mask": "#bb74e6",
  "B.Mask": "#719abc",
  "F.Paste": "#a7bad1",
  "B.Paste": "#628f9c",
  "F.Fab": "#83ced5",
  "B.Fab": "#87a2aa",
  Pads: "#ffc758",
  Vias: "#e5b578",
  Packages: "#518880",
  Wires: "#4fdab0",
  Pins: "#e39869",
  Labels: "#e5e9ec",
  "Global labels": "#f2937f",
  "Hierarchical labels": "#d6b25f",
  Fields: "#79cfcf",
  "Pin names": "#79cfcf",
  "Pin numbers": "#ec8d80",
  Text: "#92a8ff",
  "Drawing sheet": "#8c6a6a",
  Symbols: "#eab968",
  Buses: "#669aff",
  "No-connect flags": "#75baff",
};
export const color = (l) => palette[l] || "#90a5b4";
export const defaultHidden = (l) =>
  l === "B.SilkS" || /Mask|Paste|Fab|CrtYd|Courtyard|User/.test(l);
export const defaultSet = (doc) => new Set(doc.layers.filter(defaultHidden));
const cache = new WeakMap();
function shape(p) {
  let s = new Path2D();
  for (let [x, y] of p) s.lineTo(x, y);
  return s;
}
// Imported text has a pen width and uses KiCad's stroke font. Fall back to a
// browser font for outline fonts and scripts outside the glyph table.
const layouts = new WeakMap();
function lettering(i) {
  if (i.str === undefined || !i.pen || i.face) return null;
  if (layouts.get(i)?.str !== i.str)
    layouts.set(i, { str: i.str, layout: layoutText(i) });
  return layouts.get(i).layout;
}
function strokes(i) {
  const layout = lettering(i);
  if (!layout) return null;
  const s = new Path2D();
  for (const line of layout.strokes)
    line.forEach(([x, y], n) => (n ? s.lineTo(x, y) : s.moveTo(x, y)));
  return s;
}
function prepare(doc) {
  if (cache.has(doc)) return cache.get(doc);
  let edges = contours(doc.items),
    base = new Path2D();
  for (let e of edges) base.addPath(shape(e));
  let b = doc.box;
  if (!edges.length) base.rect(b.x - b.w / 2, b.y - b.h / 2, b.w, b.h);
  let order = (i) =>
    i.layer === "Drawing sheet"
      ? -2
      : i.body
        ? -1
        : i.noConnect
          ? 7
          : i.zone
            ? 0
            : i.track
              ? i.layer === "F.Cu"
                ? 2
                : 1
              : i.layer === "Packages"
                ? 3
                : i.layer === "Pads" || i.layer === "Vias"
                  ? 4
                  : i.str
                    ? 6
                    : 5;
  let objects = doc.items
    .slice()
    .sort((a, b) => order(a) - order(b))
    .map((i) => [i, i.points ? shape(i.points) : strokes(i)]);
  let data = { base, objects, edges };
  cache.set(doc, data);
  return data;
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
export function paint(
  ctx,
  doc,
  hidden,
  selection,
  flipped = false,
  physical = false,
) {
  let { base, objects } = prepare(doc);
  ctx.lineJoin = ctx.lineCap = "round";
  if (!doc.schematic) {
    ctx.fillStyle = physical ? "#063c2e" : "#074438";
    ctx.fill(base, "evenodd");
  }
  const matrix = ctx.getTransform();
  const pixel =
    (globalThis.devicePixelRatio || 1) / Math.hypot(matrix.a, matrix.b);
  const block =
    selection?.type === "sheet" && !hidden.has("Sheets")
      ? selection.block
      : null;
  if (block) {
    ctx.fillStyle = "rgba(102, 228, 188, 0.17)";
    ctx.fillRect(block.x, block.y, block.w, block.h);
  }
  let sel = selection?.key,
    field = selection?.type;
  for (let pass = 0; pass < (sel ? 2 : 1); pass++) {
    for (let [i, p] of objects) {
      if (
        hidden.has(i.layer) ||
        (i.reference && hidden.has("References")) ||
        (i.zone && hidden.has("Zones"))
      )
        continue;
      if (i.side?.endsWith(".Cu") && hidden.has(i.side)) continue;
      if (
        physical &&
        i.side?.endsWith(".Cu") &&
        i.side !== (flipped ? "B.Cu" : "F.Cu") &&
        !i.hole
      )
        continue;
      const match = sel && i[field] === sel;
      if (!!match !== !!pass) continue;
      let ink = match
        ? "#ffef78"
        : i.ink || color(physical ? i.layer.replace(/^B\./, "F.") : i.layer);
      let opacity = sel && !match ? 0.22 : i.dim && !match ? 0.5 : 1;
      // Copper under solder mask only shows through it.
      const covered =
        physical && i.open && !match && !i.open.includes(flipped ? "B" : "F");
      if (covered) {
        ink = color("F.Cu");
        opacity *= 0.17;
      }
      if (i.zone) opacity *= match ? 0.58 : physical ? 0.13 : 0.19;
      if (i.track)
        opacity *= match
          ? 1
          : physical
            ? 0.17
            : i.layer === (flipped ? "B" : "F") + ".Cu"
              ? 0.87
              : 0.68;
      ctx.globalAlpha = opacity;
      if (i.layer === "Packages" && !match) ink = "#0a302d";
      if (i.noConnect) {
        // Keep the X legible when the whole sheet fits the viewport.
        const r = Math.max(0.61, 2.4 * pixel);
        ctx.beginPath();
        ctx.moveTo(i.x - r, i.y - r);
        ctx.lineTo(i.x + r, i.y + r);
        ctx.moveTo(i.x - r, i.y + r);
        ctx.lineTo(i.x + r, i.y - r);
        ctx.strokeStyle = ink;
        ctx.lineWidth = Math.max(0.1524, 1.25 * pixel);
        ctx.stroke();
      } else if (i.str !== undefined && p) {
        ctx.save();
        ctx.translate(i.x, i.y);
        ctx.rotate((i.angle || 0) * rad);
        if (i.mirror) ctx.scale(-1, 1);
        if (i.knockout) {
          const { x, y, w, h } = lettering(i).box,
            m = i.pen / 2 + i.size / 9;
          ctx.fillStyle = ink;
          ctx.fillRect(x - w / 2 - m, y - h / 2 - m, w + 2 * m, h + 2 * m);
        }
        ctx.strokeStyle = i.knockout ? "#074438" : ink;
        ctx.lineWidth = Math.max(i.pen, 0.8 * pixel);
        ctx.stroke(p);
        ctx.restore();
      } else if (p) {
        ctx.strokeStyle = ctx.fillStyle = ink;
        ctx.lineWidth = (i.width || 0.13) * (match ? 1.45 : 1);
        if (
          match &&
          doc.schematic &&
          field === "net" &&
          (i.layer === "Wires" || i.layer === "Buses")
        ) {
          ctx.lineWidth = Math.max(ctx.lineWidth, 2.5 * pixel);
        }
        if (doc.schematic)
          ctx.lineWidth = Math.max(
            ctx.lineWidth,
            (i.busEntry ? 1.25 : 1) * pixel,
          );
        if (i.body) ctx.fillStyle = match ? "#45411f" : "#2a2922";
        if (i.fill) ctx.fill(p);
        if (i.dash) ctx.setLineDash(i.dash);
        if (!i.solid && (!i.zone || !i.fill)) ctx.stroke(p);
        if (i.dash) ctx.setLineDash([]);
      } else if (i.str) {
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
          (i.bold ? "800" : i.size > 1 && !i.pen ? "600" : "500") +
          " 100px " +
          (i.face ? JSON.stringify(i.face) + ", " : "") +
          (doc.schematic || i.bold || i.pen
            ? "Inter Variable, sans-serif"
            : "Consolas, monospace");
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
      } else if (i.w && i.h) {
        ctx.save();
        ctx.translate(i.x, i.y);
        ctx.rotate((i.angle || 0) * rad);
        ctx.fillStyle = ink;
        ctx.beginPath();
        ctx.roundRect(
          -i.w / 2,
          -i.h / 2,
          i.w,
          i.h,
          i.round ? Math.min(i.w, i.h) / 2 : Math.max(0, i.radius ?? 0.065),
        );
        if (!i.npth) {
          ctx.fill();
          if (!physical) {
            ctx.strokeStyle = "#152d27";
            ctx.lineWidth = 0.062;
            ctx.stroke();
          }
        }
        if (i.hole) {
          const high = i.slot || i.hole;
          if (covered) ctx.globalAlpha = 0.6;
          ctx.beginPath();
          ctx.roundRect(
            -i.hole / 2,
            -high / 2,
            i.hole,
            high,
            Math.min(i.hole, high) / 2,
          );
          ctx.fillStyle = "#0c1417";
          ctx.fill();
        }
        ctx.restore();
      }
    }
  }
  ctx.globalAlpha = 1;
  if (block) {
    ctx.strokeStyle = "#66e4bc";
    ctx.lineWidth = Math.max(2.5 * pixel, 0.45);
    ctx.strokeRect(block.x, block.y, block.w, block.h);
  }
  if (selection?.type === "ref" && !physical)
    for (const part of doc.parts.filter((p) => p.ref === sel)) {
      let { x, y, w, h } = part;
      ctx.strokeStyle = "#fff496";
      ctx.lineWidth = 0.2;
      ctx.strokeRect(x - w / 2 - 0.62, y - h / 2 - 0.62, w + 1.24, h + 1.24);
    }
}
export function sheetAt(doc, [x, y], hidden, margin = 0) {
  if (!doc.schematic || hidden.has("Sheets")) return;
  return doc.blocks?.find(
    (b) =>
      x >= b.x - margin &&
      x <= b.x + b.w + margin &&
      y >= b.y - margin &&
      y <= b.y + b.h + margin,
  );
}
function onText(i, [x, y]) {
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
export function pick(doc, q, hidden, tol) {
  let hit,
    near = tol;
  const [x, y] = q;
  let trace = null,
    traceGap = tol;
  for (let i of doc.items) {
    if (hidden.has(i.layer) || hidden.has(i.side) || i.zone) continue;
    if (i.w) {
      const [dx, dy] = rotate([x - i.x, y - i.y], -i.angle || 0);
      if (Math.abs(dx) < i.w / 2 + 0.08 && Math.abs(dy) < i.h / 2 + 0.08) {
        if (i.ref) return { type: "ref", key: i.ref };
        if (i.net) return { type: "net", key: i.net };
      }
    }
    if (i.points && i.net) {
      for (let j = 1; j < i.points.length; j++) {
        let a = i.points[j - 1],
          b = i.points[j],
          dx = b[0] - a[0],
          dy = b[1] - a[1];
        let t = Math.max(
          0,
          Math.min(
            1,
            ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy || 1),
          ),
        );
        let gap = dist([a[0] + t * dx, a[1] + t * dy], q) - (i.width || 0) / 2;
        if (
          doc.schematic &&
          (i.layer === "Wires" || i.layer === "Buses") &&
          gap < traceGap
        ) {
          traceGap = gap;
          trace = { type: "net", key: i.net };
        }
        if (gap < near) {
          near = gap;
          hit = { type: "net", key: i.net };
        }
      }
    }
    if (i.str && (i.ref || i.net) && onText(i, q))
      hit = { type: i.net ? "net" : "ref", key: i.net || i.ref };
  }
  // Wire ends often fall inside symbol bounds. Their visible strokes take
  // precedence, but leave the symbol body clickable near a short wire.
  if (trace && traceGap <= Math.min(tol, 0.45)) return trace;
  const part = doc.parts
    .filter(
      (p) =>
        Math.abs(p.x - x) < p.w / 2 + 0.12 &&
        Math.abs(p.y - y) < p.h / 2 + 0.12,
    )
    .sort((a, b) => a.w * a.h - b.w * b.h)[0];
  if (part) return { type: "ref", key: part.ref };
  const block = sheetAt(doc, q, hidden, 0.4 * tol);
  if (block && !hit) return { type: "sheet", block };
  if (trace && traceGap <= near) return trace;
  return hit || null;
}
