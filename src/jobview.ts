// What JobView, another app, knows of a component: src-tauri/src/jobview.rs

export interface JobviewPart {
  key: string;
  name: string;
  state: string | null;
  /** In pounds, of a pack. */
  price: number | null;
  pack: number;
}

export interface JobviewComponent {
  project: string;
  /** One if all is well, none if JobView doesn't know it. */
  parts: JobviewPart[];
  order: [title: string, status: string] | null;
}

const pounds = (n: number) => `£${n < 1 ? Number(n.toPrecision(3)).toString().replace(/^(0\.\d)$/, "$10") : n.toFixed(2)}`;

/** What to show of it, one fact a line. */
export function factsOf({ parts, order }: JobviewComponent): [string, string | undefined][] {
  const one = parts.length === 1 ? parts[0]! : null;
  const price = one && (one.price === null ? "not known" : pounds(one.price) + (one.pack === 1 ? "" : ` for ${one.pack}`));
  return [
    ["Part", one ? one.name : parts.length ? `more than one fits: ${parts.map((p) => p.name).join(", ")}` : "not on the parts list"],
    ["Price", price ?? undefined],
    ["State", one ? (one.state ?? "not needed") : undefined],
    ["Soldered in", order?.join(", ")],
  ];
}
