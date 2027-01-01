export const rad = Math.PI / 180;
export const rotate = ([x, y], a = 0) => [
  x * Math.cos(a * rad) - y * Math.sin(a * rad),
  x * Math.sin(a * rad) + y * Math.cos(a * rad),
];
export const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
export const path = (points, layer, width = 0.15, attrs = {}) => ({
  points,
  layer,
  width,
  ...attrs,
});
// Repeat the first point at the end.
export const closed = (points) => [...points, points[0]];
export const rect = (x, y, w, h, layer, width, attrs) =>
  path(
    [
      [x - w / 2, y - h / 2],
      [x + w / 2, y - h / 2],
      [x + w / 2, y + h / 2],
      [x - w / 2, y + h / 2],
      [x - w / 2, y - h / 2],
    ],
    layer,
    width,
    attrs,
  );
export const text = (x, y, str, size, attrs = {}) => ({
  x,
  y,
  str,
  size,
  layer: "F.SilkS",
  ...attrs,
});
export const pad = (x, y, w, h, num, net, attrs = {}) => ({
  x,
  y,
  w,
  h,
  num,
  net,
  layer: "Pads",
  ...attrs,
});
export function arc(center, r, from = 0, sweep = Math.PI * 2) {
  const n = Math.max(8, Math.ceil(Math.abs(sweep) * 12));
  return Array.from({ length: n + 1 }, (_, i) => {
    let a = from + (i / n) * sweep;
    return [center[0] + r * Math.cos(a), center[1] + r * Math.sin(a)];
  });
}
export function bounds(items) {
  let left = Infinity,
    right = -Infinity,
    top = Infinity,
    bottom = -Infinity;
  function add(x, y, w = 0, h = 0) {
    left = Math.min(left, x - w);
    right = Math.max(right, x + w);
    top = Math.min(top, y - h);
    bottom = Math.max(bottom, y + h);
  }
  for (let i of items)
    if (i.points) i.points.forEach(([x, y]) => add(x, y));
    else if (i.picture) add(i.x, i.y, i.wide / 2, i.high / 2);
    else if (i.shapes || i.shift) {
      // A pad whose copper is not around its middle.
      const [dx, dy] = i.shift || [0, 0];
      const outline = i.shapes?.flat() || [
        [dx - i.w / 2, dy - i.h / 2],
        [dx + i.w / 2, dy - i.h / 2],
        [dx + i.w / 2, dy + i.h / 2],
        [dx - i.w / 2, dy + i.h / 2],
      ];
      for (const p of outline) {
        const [x, y] = rotate(p, i.angle);
        add(i.x + x, i.y + y);
      }
    }
    else add(i.x, i.y, (i.w || i.size || 0) / 2, (i.h || i.size || 0) / 2);
  return {
    x: (left + right) / 2,
    y: (top + bottom) / 2,
    w: right - left,
    h: bottom - top,
  };
}
export function sheet(name, schematic = false) {
  return { name, schematic, parts: [], items: [], copper: [], problems: [] };
}
// Has "read" draw each list directly inside the file, and gives what it drew
// to a piece with that list's id. Files before KiCad 6 and damaged ones have
// things without an id of their own: those go by their place in the file.
// `made` has what came of each list before. An edit gives the lists that it
// touches anew, and what came of the others is taken over. `doc.fresh` has
// what wasn't.
export function eachPiece(root, doc, read, made = new WeakMap()) {
  const groups = [];
  doc.pieces = new Map();
  doc.fresh = { items: [], parts: [] };
  root.forEach((n, index) => {
    if (!index || !Array.isArray(n)) return;
    const before = made.get(n);
    if (before && !doc.pieces.has(before.piece.id)) {
      const { piece, locked, parts, problems } = before;
      for (const i of piece.items) doc.items.push(i);
      doc.parts.push(...parts);
      doc.problems.push(...problems);
      piece.locked = locked;
      delete piece.group;
      doc.pieces.set(piece.id, piece);
      return;
    }
    const [first, parts] = [doc.items.length, doc.parts.length],
      problems = doc.problems.length;
    read(n);
    const list = (k) => n.find((e) => Array.isArray(e) && e[0] === k),
      value = (k) => list(k)?.[1];
    const own = value("uuid") || value("tstamp") || value("id");
    let id = own;
    if (!id || doc.pieces.has(id)) id = (id ?? "") + "#" + index;
    // A track with its length tuned is one too.
    if (n[0] === "group" || n[0] === "generated") {
      const members = n.find((e) => e[0] === "members") || [];
      const locked = value("locked") === "yes";
      groups.push({ id, members: members.slice(1), locked });
    }
    const items = doc.items.slice(first);
    if (!items.length) return;
    const piece = {
      id,
      kind: n[0],
      locked: value("locked") === "yes" || n.includes("locked"),
      items,
      ...(list("at") && {
        at: list("at").slice(1, 3).map(Number),
        angle: Number(list("at")[3] ?? 0) || 0,
      }),
      ...(list("mirror") && { mirrored: true }),
      ...(doc.parts.length > parts && { ref: doc.parts.at(-1).ref }),
    };
    for (const i of items) {
      i.from = piece;
      doc.fresh.items.push(i);
    }
    doc.fresh.parts.push(...doc.parts.slice(parts));
    doc.pieces.set(id, piece);
    if (id === own)
      made.set(n, {
        piece,
        locked: piece.locked,
        parts: doc.parts.slice(parts),
        problems: doc.problems.slice(problems),
      });
  });
  // A group can be in another one. Its members are all those of the outermost.
  const inside = new Map(groups.flatMap((g) => g.members.map((m) => [m, g])));
  const everyone = new Map(groups.map((g) => [g, []]));
  for (const piece of doc.pieces.values()) {
    let group = inside.get(piece.id);
    for (let deep = 0; deep < 20 && inside.has(group?.id); deep++) {
      piece.locked ||= group.locked;
      group = inside.get(group.id);
    }
    if (!group) continue;
    piece.locked ||= group.locked;
    piece.group = everyone.get(group);
    piece.group.push(piece.id);
  }
}
export function finish(doc) {
  const edges = doc.items.filter((i) => i.layer === "Edge.Cuts" && i.points);
  doc.box = bounds(edges.length ? edges : doc.items);
  if (doc.page && !doc.items.length) doc.box = { x: 0, y: 0, w: 0, h: 0 };
  if (!Number.isFinite(doc.box.x + doc.box.y + doc.box.w + doc.box.h))
    throw Error("No displayable geometry in " + doc.name);
  if (doc.page) {
    // Show the whole page, and anything placed outside it.
    const { w, h } = doc.page;
    doc.box = bounds([doc.box, { x: w / 2, y: h / 2, w, h }]);
  }
  doc.box.w = Math.max(doc.box.w, 1);
  doc.box.h = Math.max(doc.box.h, 1);
  doc.layers = [...new Set(doc.items.map((i) => i.layer))];
  doc.nets = [...new Set(doc.items.map((i) => i.net).filter(Boolean))].sort(
    sort,
  );
  doc.parts.sort((a, b) => sort(a.ref, b.ref));
  return doc;
}
const collator = new Intl.Collator("en", { numeric: true });
export const sort = (a, b) => collator.compare(a, b);
export function contours(items) {
  let segments = items
      .filter((i) => i.layer === "Edge.Cuts" && i.points?.length)
      .map((i) => i.points.slice()),
    out = [];
  while (segments.length) {
    let p = segments.pop();
    while (dist(p[0], p.at(-1)) > 0.02) {
      let index = segments.findIndex(
        (s) => dist(s[0], p.at(-1)) < 0.02 || dist(s.at(-1), p.at(-1)) < 0.02,
      );
      if (index < 0) break;
      let [s] = segments.splice(index, 1);
      if (dist(s[0], p.at(-1)) > 0.02) s.reverse();
      for (let j = 1; j < s.length; j++) p.push(s[j]);
    }
    if (p.length > 2 && dist(p[0], p.at(-1)) <= 0.02) out.push(p);
  }
  return out.sort((a, b) => {
    let A = bounds([{ points: a }]),
      B = bounds([{ points: b }]);
    return B.w * B.h - A.w * A.h;
  });
}
