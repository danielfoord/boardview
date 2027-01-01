// Moves and turns things on the sheets of the examples, and looks whether everything is still connected.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { contacts, follow, type Followed, type Line, type Spot, Wiring, wiringOf } from "./follow.ts";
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
