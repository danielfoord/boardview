import assert from "node:assert/strict";
import { test } from "node:test";
import { INK, layerColour } from "./colours.ts";

const NAMES = [
  ...["F.Cu", "B.Cu", "In1.Cu", "In2.Cu", "In3.Cu", "In4.Cu", "F.SilkS", "B.SilkS", "Edge.Cuts", "F.Mask", "B.Mask", "F.Paste", "B.Paste", "F.Fab", "B.Fab", "Pads", "Vias"],
  ...["Wires", "Buses", "Pins", "Labels", "Global labels", "Hierarchical labels", "Fields", "Pin names", "Pin numbers", "Text", "Drawing sheet", "Symbols", "Sheets", "Drawings", "No-connect flags"],
];
const parts = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
/** As WCAG has it: 4.5 for text, 3 for shapes. */
function contrast(a: string, b: string): number {
  const light = (hex: string) => parts(hex).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i]!, 0);
  const [more, less] = [light(a), light(b)].sort((x, y) => y - x);
  return (more! + 0.05) / (less! + 0.05);
}
function isAmber(hex: string): boolean {
  const [r, g, b] = parts(hex) as [number, number, number], range = Math.max(r, g, b) - Math.min(r, g, b);
  const hue = r >= g ? (60 * (g - b)) / range : 120 + (60 * (b - r)) / range;
  return range > 0.2 && b === Math.min(r, g, b) && hue > 25 && hue < 70;
}

test("only what is selected is amber or yellow", () => {
  for (const theme of ["dark", "light"] as const) {
    assert.ok(isAmber(INK[theme].found));
    for (const name of NAMES) assert.ok(!isAmber(layerColour(name, theme)), `${name} on ${theme}: ${layerColour(name, theme)}`);
  }
});

test("what differs from a library can be read on both grounds", () => {
  for (const { back, same, onlyHere, onlyThere } of Object.values(INK)) {
    assert.ok(contrast(same, back) >= 3, `${same} on ${back}`);
    for (const ink of [onlyHere, onlyThere]) assert.ok(contrast(ink, back) >= 4.5 && !isAmber(ink), `${ink} on ${back}`);
  }
});

test("what is selected can be seen, and its text can be read", () => {
  for (const { back, board, found, foundText, foundGround, foundKnockout } of Object.values(INK)) {
    assert.ok(contrast(found, back) >= 3, `${found} on ${back}`);
    for (const ground of foundGround === "transparent" ? [back, board] : [foundGround]) assert.ok(contrast(foundText, ground) >= 4.5, `${foundText} on ${ground}`);
    assert.ok(contrast(foundKnockout, found) >= 4.5, `${foundKnockout} on ${found}`);
  }
});
