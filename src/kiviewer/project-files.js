export const stem = (name) => name.replace(/\.kicad_(pcb|sch|pro)$/i, "");
export const leaf = (path) => path.split("/").at(-1);
