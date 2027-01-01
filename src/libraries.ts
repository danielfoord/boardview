// The libraries of a project, as libraries.rs lists them.

export type What = "symbols" | "footprints";

export interface Library {
  name: string;
  what: What;
  about: string;
  uri: string;
  path: string | null;
  table: string;
  /** "project", "user", or the name of a table inside another, such as KiCad's own. */
  group: string;
  /** It can be taken out of its table. */
  mine: boolean;
  /** What is in it can be changed here. */
  own: boolean;
  /** Null until it was read, and if it can't be. */
  count: number | null;
  problems: string[];
}

const title = (group: string) => (group === "project" ? "In this project" : group === "user" ? "Yours, for all projects" : group === "KiCad" ? "KiCad's" : group);

/** Those with all words in their name or what is said about them, in the groups that they come in. Those with a problem are found by "problem" too. */
export function grouped(all: readonly Library[], what: What, words: string): [title: string, libraries: Library[]][] {
  const wanted = words.toLowerCase().split(/\s+/), groups = new Map<string, Library[]>();
  for (const l of all) {
    const text = [l.name, l.about, l.uri, ...(l.problems.length ? ["problem", ...l.problems] : [])].join(" ").toLowerCase();
    if (l.what === what && wanted.every((w) => text.includes(w))) groups.set(l.group, [...(groups.get(l.group) ?? []), l]);
  }
  return [...groups].map(([group, libraries]) => [title(group), libraries]);
}

/** What a library in a file or folder is called, if the user has nothing else in mind. */
export const nameOf = (path: string) => path.replace(/[\\/]+$/, "").split(/[\\/]/).at(-1)!.replace(/\.(kicad_symdir|kicad_sym|pretty)$/, "");
