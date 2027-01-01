// Moves and turns things on the sheets of the examples, and looks whether everything is still connected.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { contacts, cornerAt, follow, followCorner, type Followed, type Line, type Spot, Wiring, wiringOf } from "./follow.ts";
import { openProject } from "./project.ts";
import type { Doc, Piece, Point } from "./types.ts";

const files = process.env.SHEETS?.split(",") ?? ["night-light", "test-card"].map((name) => fileURLToPath(new URL(`../examples/${name}/${name}.kicad_pro`, import.meta.url)));
const docs: Doc[] = (await Promise.all(files.map((f) => openProject(f, (path) => readFile(path))))).flatMap((p) => p.sheets);

type Thing = Line | Spot;
const isLine = (t: Thing): t is Line => "ends" in t;
const key = (p: Point) => p.map((v) => Math.round(v * 1e4)).join();
const plain = ([x, y]: Point): Point => [Math.round(x * 1e4) / 1e4, Math.round(y * 1e4) / 1e4];

/** What is connected, by the pieces, and their pins as they were numbered before. */
function connections(all: Wiring, was: (p: Piece, at: Point) => string): Map<string, number> {
  const found = new Map<string, number>();
  for (const [t, n] of all.groups()) if (t.from && (isLine(t) || t.kind === "pin" || t.kind === "label" || t.kind === "cross")) found.set(isLine(t) ? t.from.id : was(t.from, t.at), n);
  return found;
}

/** Pairs that were connected and no longer are, and pairs that now are and weren't. */
function compare(before: Map<string, number>, after: Map<string, number>): { lost: string[]; new: string[] } {
  const check = (a: Map<string, number>, b: Map<string, number>) => {
    const to = new Map<number, [string, number]>(), wrong: string[] = [];
    for (const [name, n] of a) {
      const m = b.get(name);
      if (m === undefined) continue;
      const [first, other] = to.get(n) ?? [name, m];
      to.set(n, [first, other]);
      if (other !== m) wrong.push(`${first} ${name}`);
    }
    return wrong;
  };
  return { lost: check(before, after), new: check(after, before) };
}

/** Whether what moved lies on something else now, which isn't for the wires to say. */
function lands(before: Wiring, { moved }: Followed, to: (p: Point) => Point): boolean {
  const stays = new Wiring(), groups = before.groups(), old = new Map<Thing, number>();
  for (const t of before.things) if (!moved.has(t.from!)) old.set(stays.add(t), groups.get(t)!);
  for (const t of before.things) {
    if (!moved.has(t.from!)) continue;
    const next: Thing = isLine(t) ? { ...t, ends: [to(t.ends[0]), to(t.ends[1])] } : { ...t, at: to(t.at) };
    for (const other of stays.touching(next, true)) if (old.get(other) !== groups.get(t)) return true;
  }
  return false;
}

const same = (p: Piece, at: Point) => `${p.id} ${key(at)}`;
/** Numbers that look random, but are the same in each run. */
function dice(seed: number): (n: number) => number {
  return (n) => {
    seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5;
    return (seed >>> 0) % n;
  };
}

test("what was connected stays connected, wherever something is moved to, and nothing new is", () => {
  const roll = dice(20270101);
  let tried = 0, landed = 0;
  for (const doc of docs) {
    const before = wiringOf(doc), pieces = [...new Set([...before.things].map((t) => t.from!))], was = connections(before, same);
    if (!pieces.length) continue;
    for (let n = 0; n < Number(process.env.TRIES ?? 300); n++) {
      const first = pieces[roll(pieces.length)]!, some = new Set([first]);
      // Now and then a few more that are near it.
      if (roll(3) === 0) for (let m = roll(5); m--; ) some.add(pieces[roll(pieces.length)]!);
      const by: Point = [(roll(41) - 20) * 1.27, (roll(41) - 20) * 1.27];
      // And now and then it is turned as well.
      const turns = roll(3) ? 0 : roll(4), at = first.at ?? [...before.things].find((t): t is Line => isLine(t) && t.from === first)?.ends[0] ?? [0, 0];
      const to = ([x, y]: Point): Point => {
        let [u, v] = [x - at[0], y - at[1]];
        for (let n = turns; n--; ) [u, v] = [v, -u];
        return plain([at[0] + u + by[0], at[1] + v + by[1]]);
      };
      const result = follow(before, some, to), back = new Map<string, Point>();
      for (const t of before.things) if (!isLine(t) && result.moved.has(t.from!)) back.set(`${t.from!.id} ${key(to(t.at))}`, t.at);
      for (const { from, by } of result.shifted) back.set(`${from.id} ${key(plain([from.at![0] + by[0], from.at![1] + by[1]]))}`, from.at!);
      const now = connections(result.after, (p, at) => same(p, back.get(`${p.id} ${key(at)}`) ?? at)), found = compare(was, now);
      const what = `${doc.name}, ${[...some].map((p) => `${p.kind} ${p.ref ?? p.id}`).join(" and ")} by ${by.map((v) => v.toFixed(2))} and ${turns * 90}°`;
      // A label can be taken off its wire, and a wire that is moved over a place where others meet leaves it.
      const loose = new Set([...some].filter((p) => /label|no_connect|flag/.test(p.kind)).map((p) => p.id));
      assert.deepEqual(found.lost.filter((l) => !l.split(" ").some((id) => loose.has(id))), [], what);
      tried++;
      if (lands(before, result, to)) landed++;
      else assert.deepEqual(found.new, [], what);
    }
  }
  assert.ok(tried >= 100 && landed < tried / 2, `${landed} of ${tried}`);
});

test("what is put somewhere connects where its pins touch a pin, a wire or a label, and nowhere else", () => {
  const night = docs.find((d) => d.name.includes("night-light"))!, there = wiringOf(night), none = new Set<Piece>();
  const part = [...night.pieces.values()].find((p) => p.ref === "C1")!, pins = [...there.things].filter((t): t is Spot => t.from === part).map((t) => t.at), [pin] = pins;
  const at = (to: Point) => contacts(there, { pieces: [part], to: ([x, y]) => plain([x + to[0] - pin![0], y + to[1] - pin![1]]) }, none).map(key);
  const wires = [...there.things].filter((t): t is Line => isLine(t) && !t.bus), [first] = wires;
  const middle = plain([(first!.ends[0][0] + first!.ends[1][0]) / 2, (first!.ends[0][1] + first!.ends[1][1]) / 2]);
  for (const place of [first!.ends[0], middle, ...[...there.things].filter((t): t is Spot => !isLine(t) && t.kind === "label").map((t) => t.at)]) assert.ok(at(place).includes(key(place)), key(place));
  // Where there is nothing.
  assert.deepEqual(at([10.16, 10.16]), []);
  // It is connected where it is, but not to what goes along.
  assert.equal(at(pin!).length, pins.length);
  assert.deepEqual(contacts(there, { pieces: [part], to: (p) => p }, new Set([...there.things].map((t) => t.from!))), []);
});

test("wires that only cross aren't connected, and one that ends on another is", () => {
  const wire = (id: string, a: Point, b: Point) => ({ id, kind: "wire", locked: false, items: [{ points: [a, b] }] }) as unknown as Piece;
  const there = wiringOf({ pieces: new Map([["a", wire("a", [0, 0], [10, 0])]]) } as unknown as Doc), put = (a: Point, b: Point) => contacts(there, { pieces: [wire("b", a, b)], to: (p) => p }, new Set());
  assert.deepEqual([put([5, -5], [5, 5]), put([5, 0], [5, 5]), put([10, -5], [10, 5]), put([12, -5], [12, 5])], [[], [[5, 0]], [[10, 0]], []]);
});

test("a corner that is dragged takes its wires along, and nothing else is connected or comes off", () => {
  const roll = dice(20270102);
  let tried = 0, landed = 0;
  for (const doc of docs) {
    const before = wiringOf(doc), was = connections(before, same), corners = new Map<string, Point>();
    for (const t of before.things) if (isLine(t)) for (const e of t.ends) { const at = cornerAt(before, e, 0.1); if (at) corners.set(key(at), at); }
    const all = [...corners.values()];
    for (let n = 0; all.length && n < 150; n++) {
      const at = all[roll(all.length)]!, by: Point = [(roll(21) - 10) * 1.27, (roll(21) - 10) * 1.27], to = (p: Point): Point => plain([p[0] + by[0], p[1] + by[1]]);
      const result = followCorner(before, at, to), back = new Map<string, Point>(), what = `${doc.name}, the corner ${at} by ${by.map((v) => v.toFixed(2))}`;
      for (const t of before.things) if (!isLine(t) && result.moved.has(t.from!)) back.set(`${t.from!.id} ${key(to(t.at))}`, t.at);
      for (const { from, by } of result.shifted) back.set(`${from.id} ${key(plain([from.at![0] + by[0], from.at![1] + by[1]]))}`, from.at!);
      const now = connections(result.after, (p, q) => same(p, back.get(`${p.id} ${key(q)}`) ?? q)), found = compare(was, now), there = before.at(to(at));
      assert.deepEqual(found.lost, [], what);
      assert.ok(![...result.moved].some((p) => p.id === ""), "the corner is nothing that the app knows");
      tried++;
      if (there.ends.length + there.through.length + there.spots.length) landed++;
      else assert.deepEqual(found.new, [], what);
    }
  }
  assert.ok(tried >= 100 && landed < tried / 2, `${landed} of ${tried}`);
});

test("only what no pin holds is a corner", () => {
  const wire = (id: string, ...points: Point[]) => ({ id, kind: "wire", locked: false, items: [{ points }] }) as unknown as Piece, pin = { id: "U1", kind: "symbol", ref: "U1", locked: false, items: [{ joint: [0, 0] }] } as unknown as Piece;
  const on = wiringOf({ pieces: new Map([wire("a", [0, 0], [10, 0]), wire("b", [10, 0], [10, 9]), pin].map((p) => [p.id, p])) } as unknown as Doc);
  assert.deepEqual([cornerAt(on, [10.2, 0.1], 0.5), cornerAt(on, [10, 9.3], 0.5), cornerAt(on, [0.1, 0], 0.5), cornerAt(on, [5, 0], 0.5)], [[10, 0], [10, 9], null, null]);
});

const wire = (id: string, ...points: Point[]) => ({ id, kind: "wire", locked: false, items: [{ points }] }) as unknown as Piece;
const wiringWith = (...all: Piece[]) => wiringOf({ pieces: new Map(all.map((p) => [p.id, p])) } as unknown as Doc);
const dragged = (on: Wiring, at: Point, x: number, y: number) => followCorner(on, at, ([a, b]) => plain([a + x, b + y]));
/** The wires that are there then, each from left to right. */
const ways = (after: Wiring) => [...after.things].filter(isLine).map((t) => [...t.ends].sort((p, q) => p[0] - q[0] || p[1] - q[1]).map((p) => plain(p).join()).join(" ")).sort();

test("the far ends stay where they are when a corner is dragged, also those that lead nowhere", () => {
  const two = wiringWith(wire("a", [0, 0], [10.16, 0]), wire("b", [10.16, 0], [10.16, 10.16]));
  for (const [x, y] of [[5.08, 0], [0, 5.08], [2.54, -5.08], [-15.24, 2.54]] as const) {
    const { after, moved } = dragged(two, [10.16, 0], x, y), ends = [...after.things].filter(isLine).flatMap((t) => t.ends.map((p) => plain(p).join()));
    for (const p of ["0,0", "10.16,10.16", plain([10.16 + x, y]).join()]) assert.ok(ends.includes(p), `${x},${y}: nothing ends at ${p}`);
    assert.ok(after.joined([0, 0], [10.16, 10.16]) && moved.size === 0);
  }
  // A loose end is only pulled out.
  assert.deepEqual(ways(dragged(two, [0, 0], -5.08, 0).after), ["-5.08,0 10.16,0", "10.16,0 10.16,10.16"]);
});

test("a wire that was slanted stays so, and one that was straight stays that", () => {
  const two = wiringWith(wire("a", [0, 0], [10.16, 5.08]), wire("b", [10.16, 5.08], [20.32, 0]));
  assert.deepEqual(ways(dragged(two, [10.16, 5.08], 0, 2.54).after), ["0,0 10.16,7.62", "10.16,7.62 20.32,0"]);
  const square = ways(dragged(wiringWith(wire("a", [0, 0], [10.16, 0]), wire("b", [10.16, 0], [10.16, 10.16])), [10.16, 0], 5.08, 2.54).after);
  assert.ok(square.every((w) => { const [[a, b], [c, d]] = w.split(" ").map((p) => p.split(",").map(Number)) as [Point, Point]; return a === c || b === d; }), square.join(" · "));
});

test("a corner that is dragged onto another wire gets a dot there, and one that had a dot takes it along", () => {
  const two = [wire("a", [0, 0], [10, 0]), wire("b", [10, 0], [10, 9])], on = wiringWith(...two, wire("other", [20, -9], [20, 20]));
  const onto = dragged(on, [10, 0], 10, 2), beside = dragged(on, [10, 0], 5, 2);
  assert.deepEqual([onto.junctions, beside.junctions], [[[20, 2]], []]);
  assert.ok(onto.after.joined([20, -9], [10, 9]) && !beside.after.joined([20, -9], [10, 9]));
  const dot = { id: "dot", kind: "junction", locked: false, at: [10, 0], items: [] } as Piece, three = dragged(wiringWith(...two, wire("c", [10, 0], [14, -3]), dot), [10, 0], 2, 1);
  assert.deepEqual([three.junctions, three.removed, [...three.moved].map((p) => p.id), three.after.at([12, 1]).ends.length], [[], [], ["dot"], 3]);
});
