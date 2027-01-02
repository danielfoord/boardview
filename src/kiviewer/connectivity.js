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

// Construct independent electrical graphs for buses and ordinary wires.
// As KiCad does it: a wire is joined at its ends, and in its middle only by a
// junction, a label or a bus entry. Labels and supplies with one name are one
// net on a sheet, also if a stronger name is on it.
export function connectSchematic(doc, wires, anchors) {
  const busEnds = new Set(),
    wireEnds = new Set();
  for (const line of wires) {
    const ends = line.layer === "Buses" ? busEnds : wireEnds;
    for (const p of line.points) ends.add(key(p));
  }
  // A bus entry is drawn between two endpoints but only belongs to the
  // individual signal. KiCad can store either end as its starting position.
  for (const item of doc.items) {
    if (!item.busEntry) continue;
    const [a, b] = item.points;
    const wireEnd = item.points.find(
      (p) => wireEnds.has(key(p)) && !busEnds.has(key(p)),
    );
    const at = wireEnd || (busEnds.has(key(a)) ? b : a);
    anchors.push({ at, item, signal: true });
  }
  for (const a of anchors) {
    const point = key(a.at);
    a.bus =
      !a.signal &&
      !a.pin &&
      !wireEnds.has(point) &&
      (busEnds.has(point) ||
        (a.joins && wires.some((l) => l.layer === "Buses" && isOn(l, a.at))));
    if (a.junction && a.bus) a.item.layer = "Buses";
  }
  for (const bus of [false, true]) {
    const lines = wires.filter((l) => (l.layer === "Buses") === bus);
    const terminals = anchors.filter((a) => a.bus === bus);
    const points = new Map(),
      byX = new Map(),
      byY = new Map();
    function index(map, n, p) {
      if (!map.has(n)) map.set(n, []);
      map.get(n).push(p);
    }
    function point(at) {
      const id = key(at);
      if (!points.has(id)) {
        const p = { x: coord(at[0]), y: coord(at[1]), id };
        p.parent = p;
        points.set(id, p);
        index(byX, p.x, p);
        index(byY, p.y, p);
      }
      return points.get(id);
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
    for (const a of terminals)
      if (a.joins || a.signal) point(a.at).joins = true;
      else point(a.at);
    for (const line of lines) for (const at of line.points) point(at);
    for (const line of lines) {
      for (let i = 1; i < line.points.length; i++) {
        const a = point(line.points[i - 1]),
          b = point(line.points[i]);
        join(a, b);
        const candidates =
          a.x === b.x
            ? byX.get(a.x)
            : a.y === b.y
              ? byY.get(a.y)
              : points.values();
        for (const p of candidates) {
          if (!p.joins || p === a || p === b) continue;
          if (
            p.x < Math.min(a.x, b.x) ||
            p.x > Math.max(a.x, b.x) ||
            p.y < Math.min(a.y, b.y) ||
            p.y > Math.max(a.y, b.y)
          )
            continue;
          if ((p.x - a.x) * (b.y - a.y) === (p.y - a.y) * (b.x - a.x))
            join(a, p);
        }
      }
    }
    const named = new Map();
    for (const a of terminals) {
      if (!a.same) continue;
      const first = named.get(a.name);
      if (first) join(first, point(a.at));
      else named.set(a.name, point(a.at));
    }
    const groups = new Map();
    function group(at) {
      const r = root(point(at));
      if (!groups.has(r))
        groups.set(r, { items: [], pins: [], label: "", rank: -1 });
      return groups.get(r);
    }
    for (const line of lines) group(line.points[0]).items.push(line);
    for (const a of terminals) {
      const g = group(a.at);
      if (a.pin) g.pins.push(a.item);
      if (a.item) g.items.push(a.item);
      // Of two that are as strong the first one in the alphabet counts.
      if (
        a.name &&
        (a.rank > g.rank || (a.rank === g.rank && a.name < g.label))
      ) {
        g.label = a.name;
        g.rank = a.rank;
      }
    }
    let count = 0;
    for (const g of groups.values()) {
      if (!g.label && !g.pins.length && !g.items.length) continue;
      if (!g.label && g.items.length === 1 && g.pins.length === 1) continue;
      // Local identities let numbered pads resolve unnamed wires to PCB nets.
      const name =
        g.label || (bus ? "Bus " : "Wire ") + ++count + " · " + doc.name;
      for (const item of g.items) item.net = name;
    }
  }
}
