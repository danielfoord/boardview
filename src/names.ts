// Telling projects of the same name apart.

/** For each file the folders it is in, as few as tell it from the others with its name. Empty if no other has it. */
export function hintsOf(files: string[]): string[] {
  const all = files.map((f) => f.split(/[\\/]/)), end = (of: string[], n: number) => of.slice(-n).join("/");
  return all.map((mine) => {
    const others = all.filter((o) => o !== mine && o.at(-1) === mine.at(-1));
    let n = 1;
    while (n < mine.length && others.some((o) => end(o, n) === end(mine, n))) n++;
    return mine.slice(-n, -1).join("/");
  });
}
