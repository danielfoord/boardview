// Coordinates are in millimetres. Quantize once to absorb rotation noise.
const coord = (n) => Math.round(n * 10000);
const key = ([x, y]) => coord(x) + "," + coord(y);

// Whether a point is on a line, between two of its corners.
const isOn = (line, [x, y]) =>
  line.points.some((b, i) => {
    const a = line.points[i - 1];
    if (!a) return false;
    const [u, v, p, q] = [b[0] - a[0], b[1] - a[1], x - a[0], y - a[1]].map(
      coord,
    );
    return (
      u * q === v * p &&
      p * u >= 0 &&
      q * v >= 0 &&
      p * p + q * q <= u * u + v * v
    );
  });

// Construct the electrical graph of a sheet as KiCad does it: a wire or a bus is
// joined at its ends, and in its middle only by a junction or a label. Where a
// wire and a bus only meet they aren't joined, but a pin, a junction or a label
// there joins both. Labels and supplies with one name are one net on a sheet,
// also if a stronger name is on it.
export function connectSchematic(doc, wires, anchors) {
  const isBus = (line) => line.layer === "Buses",
    onBus = (at) => wires.some((l) => isBus(l) && isOn(l, at)),
    wireEnds = new Set(
      wires.filter((l) => !isBus(l)).flatMap((l) => l.points.map(key)),
    );
  // A bus entry is drawn between two endpoints but only belongs to the
  // individual signal. KiCad can store either end as its starting position.
  const entries = doc.items
    .filter((item) => item.busEntry)
    .map((item) => ({ item, free: item.points.filter((p) => !onBus(p)) }));
  for (const { junction, item, at } of anchors)
    if (junction && !wireEnds.has(key(at)) && onBus(at)) item.layer = "Buses";

  const nodes = { wire: new Map(), bus: new Map() },
    byX = { wire: new Map(), bus: new Map() },
    byY = { wire: new Map(), bus: new Map() },
    kindOf = (line) => (isBus(line) ? "bus" : "wire");
  function index(map, n, p) {
    if (!map.has(n)) map.set(n, []);
    map.get(n).push(p);
  }
  function node(kind, at) {
    const id = key(at);
    if (!nodes[kind].has(id)) {
      const p = { x: coord(at[0]), y: coord(at[1]) };
      p.parent = p;
      nodes[kind].set(id, p);
      index(byX[kind], p.x, p);
      index(byY[kind], p.y, p);
    }
    return nodes[kind].get(id);
  }
  function root(p) {
    while (p !== p.parent) {
      p.parent = p.parent.parent;
      p = p.parent;
    }
    return p;
  }
  function join(p, q) {
    root(q).parent = root(p);
  }
  for (const line of wires) for (const at of line.points) node(kindOf(line), at);
  for (const { joins, at } of anchors)
    if (joins) for (const kind of ["wire", "bus"]) node(kind, at).joins = true;
  for (const { at } of anchors) {
    const p = node("wire", at),
      bus = nodes.bus.get(key(at));
    if (bus) join(p, bus);
  }
  for (const line of wires) {
    const kind = kindOf(line);
    for (let i = 1; i < line.points.length; i++) {
      const a = node(kind, line.points[i - 1]),
        b = node(kind, line.points[i]);
      join(a, b);
      const candidates =
        a.x === b.x
          ? byX[kind].get(a.x)
          : a.y === b.y
            ? byY[kind].get(a.y)
            : nodes[kind].values();
      for (const p of candidates) {
        if (!p.joins || p === a || p === b) continue;
        if (
          p.x < Math.min(a.x, b.x) ||
          p.x > Math.max(a.x, b.x) ||
          p.y < Math.min(a.y, b.y) ||
          p.y > Math.max(a.y, b.y)
        )
          continue;
        if ((p.x - a.x) * (b.y - a.y) === (p.y - a.y) * (b.x - a.x)) join(a, p);
      }
    }
  }
  // One without a bus is like a wire between what is at its ends.
  for (const { free } of entries) {
    const [a, b] = free.map((p) => nodes.wire.get(key(p)));
    if (a && b) join(a, b);
  }
  const named = new Map();
  for (const a of anchors) {
    if (!a.same) continue;
    const first = named.get(a.name);
    if (first) join(first, node("wire", a.at));
    else named.set(a.name, node("wire", a.at));
  }
  const groups = new Map();
  function group(p) {
    const r = root(p);
    if (!groups.has(r))
      groups.set(r, { items: [], pins: [], label: "", rank: -1, kind: "Bus" });
    return groups.get(r);
  }
  for (const line of wires) {
    const g = group(node(kindOf(line), line.points[0]));
    g.items.push(line);
    if (!isBus(line)) g.kind = "Wire";
  }
  for (const a of anchors) {
    const g = group(node("wire", a.at));
    if (a.pin) {
      g.pins.push(a.item);
      g.kind = "Wire";
    }
    if (a.item) g.items.push(a.item);
    // Of two that are as strong the first one in the alphabet counts.
    if (a.name && (a.rank > g.rank || (a.rank === g.rank && a.name < g.label))) {
      g.label = a.name;
      g.rank = a.rank;
    }
  }
  for (const { item, free } of entries)
    if (free.length) {
      const g = group(node("wire", free[0]));
      g.items.push(item);
      g.kind = "Wire";
    }
  const count = { Wire: 0, Bus: 0 };
  for (const g of groups.values()) {
    if (!g.label && !g.pins.length && !g.items.length) continue;
    if (!g.label && g.items.length === 1 && g.pins.length === 1) continue;
    // Local identities let numbered pads resolve unnamed wires to PCB nets.
    const name = g.label || `${g.kind} ${++count[g.kind]} · ${doc.name}`;
    for (const item of g.items) item.net = name;
  }
}
