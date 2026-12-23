// What a link from another app asks for. src-tauri/src/link.rs reads the link and refuses what isn't one.
import type { Project } from "./project.ts";
import type { Selection } from "./types.ts";

export interface Link {
  file: string;
  project: string;
  parts: string[];
  net: string | null;
}

/** The parts and the net of a link as one selection, and a sentence about those that aren't there. */
export function chosen({ parts, net }: Pick<Link, "parts" | "net">, { name, board, sheets }: Project): { selection: Selection | null; missing: string } {
  const docs = [...(board ? [board] : []), ...sheets];
  const refs = new Set(docs.flatMap((d) => d.parts.map((p) => p.ref))), nets = new Set(docs.flatMap((d) => d.nets));
  const found: Selection[] = [], missing: string[] = [];
  const look = (type: "ref" | "net", key: string, among: Set<string>) => {
    // A plus that was written as it is in a link arrives as a space: "+5V".
    const known = [key, key.replaceAll(" ", "+")].find((k) => among.has(k));
    if (known) found.push({ type, key: known });
    else missing.push(type === "net" ? `net ${key}` : key);
  };
  for (const part of new Set(parts)) look("ref", part, refs);
  if (net) look("net", net, nets);
  const [first, ...also] = found;
  return {
    selection: first ? { ...first, ...(also.length && { also }) } : null,
    missing: missing.length ? `${missing.join(", ")} ${missing.length === 1 ? "is" : "are"} not on the board or in the schematic of ${name}.` : "",
  };
}
