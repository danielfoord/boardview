// The colours of the drawings. The rest of the window has its colours in styles.css.
export type Theme = "light" | "dark";

/** Per layer: on dark, on light. Close to KiViewer's on dark. */
const LAYERS: Record<string, [string, string]> = {
  "F.Cu": ["#2fce97", "#0f8f63"],
  "B.Cu": ["#529eff", "#2467c4"],
  "In1.Cu": ["#bb83f5", "#7d43bd"],
  "In2.Cu": ["#ed737e", "#bf3a47"],
  "F.SilkS": ["#e2f5eb", "#26433a"],
  "B.SilkS": ["#c49fd9", "#7b4f95"],
  "Edge.Cuts": ["#90a5b4", "#5b6b78"],
  "F.Mask": ["#bb74e6", "#8a3db8"],
  "B.Mask": ["#719abc", "#3f6d92"],
  "F.Paste": ["#a7bad1", "#5d7390"],
  "B.Paste": ["#628f9c", "#37707f"],
  "F.Fab": ["#83ced5", "#1d7c85"],
  "B.Fab": ["#87a2aa", "#50707a"],
  Pads: ["#dde3ec", "#7c899d"],
  Vias: ["#a9b3c3", "#566175"],
  Wires: ["#4fdab0", "#0b7d55"],
  Buses: ["#669aff", "#1f4fc0"],
  Pins: ["#98a6c0", "#8f2f14"],
  Labels: ["#e5e9ec", "#1d2430"],
  "Global labels": ["#f2937f", "#b3311a"],
  "Hierarchical labels": ["#d8a0e0", "#86399a"],
  Fields: ["#79cfcf", "#0f6f74"],
  "Pin names": ["#79cfcf", "#0f6f74"],
  "Pin numbers": ["#ec8d80", "#a8382b"],
  Text: ["#92a8ff", "#2b43b8"],
  "Drawing sheet": ["#8c6a6a", "#a98585"],
  Symbols: ["#b4bfd2", "#8f2f14"],
  Sheets: ["#90a5b4", "#6a3d86"],
  Drawings: ["#90a5b4", "#4c5f8a"],
  "Net class flags": ["#90a5b4", "#5b6b78"],
  "No-connect flags": ["#75baff", "#1f63b0"],
};
const OTHER: [string, string] = ["#90a5b4", "#5b6b78"];
/** For copper layers between the first two inner ones and the back. */
const INNER: [string, string][] = [LAYERS["In1.Cu"]!, LAYERS["In2.Cu"]!, ["#f5a3e0", "#a8327f"], ["#5fd0e0", "#0f7788"]];

export function layerColour(layer: string, theme: Theme): string {
  const inner = /^In(\d+)\.Cu$/.exec(layer);
  const pair = LAYERS[layer] ?? (inner ? INNER[(Number(inner[1]) - 1) % INNER.length]! : OTHER);
  return pair[theme === "light" ? 1 : 0];
}

/** `tool` is for what a tool shows while it is used. What is selected is amber, and nothing else is amber or yellow. That is too faint for text on light, which is dark on amber there. Where a part is over the one in its library, `onlyHere` and `onlyThere` are what the other doesn't have. */
export const INK = {
  dark: { back: "#14171e", board: "#073a30", hole: "#0c1417", body: "#1f2530", found: "#ffb020", foundText: "#ffb020", foundGround: "transparent", foundBody: "#46371a", knockout: "#073a30", foundKnockout: "#073a30", sheet: "rgba(255, 176, 32, 0.14)", dim: 0.22, grid: "#4b5670", tool: "#ff8ad8", same: "#7c879b", onlyHere: "#ff7d88", onlyThere: "#58b4ff" },
  light: { back: "#fbfcfe", board: "#e3efe9", hole: "#ffffff", body: "#eef1f6", found: "#c87400", foundText: "#1d2430", foundGround: "#ffb020", foundBody: "#ffe9bd", knockout: "#e3efe9", foundKnockout: "#10151d", sheet: "rgba(255, 176, 32, 0.2)", dim: 0.24, grid: "#a9b4c6", tool: "#b01e86", same: "#7d8798", onlyHere: "#c42b3c", onlyThere: "#1668c7" },
} as const;
