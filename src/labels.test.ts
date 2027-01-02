// Labels one after the other, and the names that are offered.
import assert from "node:assert/strict";
import { test } from "node:test";
import { doubt, type Label, Labels, type Named, type Names, offers, raised, shapeFor } from "./labels.ts";

const named = (kind: Named["kind"], text: string, place = "/root", id = ""): Named => ({ kind, text, net: text, file: "a.kicad_sch", place, sheet: "/", id, at: [0, 0], part: null });
const NAMES: Names = {
  classes: ["Default", "Power"],
  members: [["/root", "D9"], ["/root", "D11"], ["/root/left", "A{slash}0"]],
  said: [
    named("label", "D10"), named("label", "D9"), named("label", "D9"), named("supply", "VA"), named("power", "GND"), named("global", "RESET", "/root/left"),
    named("sheet-pin", "IN", "/root", "left"), named("sheet-pin", "OUT{slash}A", "/root", "left"), named("sheet-pin", "OTHER", "/root", "right"),
    named("above", "IN", "/root/left"), named("label", "SCL", "/root/left"),
  ],
};
const texts = (...of: [Parameters<typeof offers>[1], string, string]) => offers(NAMES, ...of).map((o) => o.text);

test("the last number in a name goes up by one, with as many digits", () => {
  assert.deepEqual(["D0", "D9", "A09", "D099", "CLK2_N", "~{CS1}", "U3.D7", "+3V3", "D007"].map(raised), ["D1", "D10", "A10", "D100", "CLK3_N", "~{CS2}", "U3.D8", "+3V4", "D008"]);
  assert.deepEqual(["USB1{DP DM}", "I2C{SDA0 SCL0}", "D[0..7]", "A{slash}1", "{D0 D1}"].map(raised), ["USB2{DP DM}", "I3C{SDA0 SCL0}", null, "A{slash}2", null]);
  assert.deepEqual([raised("VIN"), raised(""), raised("N99999999999999999999")], [null, null, "N100000000000000000000"]);
});

test("labels go on with the next number, or stay the same", async () => {
  const from = async (text: string, counts: boolean) => {
    const asked: Label[] = [], all = new Labels({ reach: "all", text, shape: "input" }, counts, async (l) => (asked.push(l), `(${l.text})`));
    const said = [await all.first(), await all.next(), await all.next()];
    assert.ok(asked.every((l) => l.reach === "all" && l.shape === "input"));
    assert.ok(said.every((s) => s.faces === "away" && s.text === `(${s.name})`));
    return said.map((s) => s.name);
  };
  assert.deepEqual(await from("D6", true), ["D6", "D7", "D8"]);
  assert.deepEqual(await from("D6", false), ["D6", "D6", "D6"]);
  assert.deepEqual(await from("VIN", true), ["VIN", "VIN", "VIN"]);
  assert.equal((await new Labels({ reach: "sheet", text: "A", shape: "" }, false, async () => "").first()).faces, undefined, "a plain label lies along its wire");
});

test("the names on the sheet are offered for a label of it, by their numbers", () => {
  assert.deepEqual(texts("sheet", "/root", ""), ["D9", "D10", "VA", "GND", "D11"]);
  assert.deepEqual(texts("sheet", "/root/left", ""), ["IN", "SCL", "RESET", "A/0"]);
  assert.equal(offers(NAMES, "sheet", "/root", "d11")[0]!.about, "In a bus on this sheet");
  assert.equal(offers(NAMES, "sheet", "/root", "gn")[0]!.about, "On this sheet, and on the whole project");
  const both = { classes: [], members: [], said: [named("label", "GND"), named("power", "GND")] };
  assert.deepEqual(offers(both, "sheet", "/root", ""), [{ text: "GND", about: "On this sheet" }], "each name is offered once");
});

test("supplies come first for a label for the whole project, then other labels, then what is on the sheet", () => {
  assert.deepEqual(texts("all", "/root", ""), ["GND", "RESET", "D9", "D10", "VA"]);
});

test("for the sheet above its pins that have no label yet come first", () => {
  const [first, ...rest] = offers(NAMES, "above", "/root/left", "");
  assert.deepEqual([first, rest.map((o) => o.text)], [{ text: "OUT/A", about: "Pin of this sheet, without a label here" }, ["IN", "RESET", "SCL"]]);
});

test("net classes are offered for a net class label", () => {
  assert.deepEqual(texts("class", "/root", "pow"), ["Power"]);
});

test("what was typed can be anywhere in a name, and those that begin with it come first", () => {
  const names = { classes: [], members: [], said: ["SDA", "I2C_SDA", "sda2", "SCL"].map((t) => named("label", t)) };
  assert.deepEqual(offers(names, "sheet", "/root", " sda").map((o) => o.text), ["SDA", "sda2", "I2C_SDA"]);
});

test("a name that is somewhere else is no surprise", () => {
  const says = (reach: Label["reach"], text: string, place: string) => doubt(NAMES, { reach, text }, place);
  assert.match(says("sheet", "GND", "/root/left"), /^There is a supply .* isn't connected to it/);
  assert.match(says("sheet", "RESET", "/root"), /label for the whole project/);
  assert.deepEqual([says("sheet", "GND", "/root"), says("all", "GND", "/root/left"), says("sheet", "NEW", "/root")], ["", "", ""]);
  assert.equal(says("above", "IN", "/root"), "No sheet is above this one.");
  assert.match(says("above", "OTHER", "/root/left"), /no such pin yet/);
  assert.deepEqual([says("above", "OUT/A", "/root/left"), says("above", "", "/root/left")], ["", ""]);
});

test("another kind keeps the shape if it has such a one", () => {
  assert.deepEqual([shapeFor("all", "output"), shapeFor("above", ""), shapeFor("class", "output"), shapeFor("sheet", "output")], ["output", "input", "round", ""]);
});
