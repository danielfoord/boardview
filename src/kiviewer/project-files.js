// Keep relative paths so two sheets with the same basename remain distinct.
export const isProject = (name) => /\.kicad_pro$/i.test(name);
export const isArchive = (name) => /\.zip$/i.test(name);
export const isDesign = (name) => /\.kicad_(sch|pcb|pro)$/i.test(name);
export const isDrawingSheet = (name) => /\.kicad_wks$/i.test(name);
export const isModel = (name) =>
  /\.(step|stp|wrl)(\.gz)?$|\.(stpz|wrz)$/i.test(name);
export const stem = (name) => name.replace(/\.kicad_(pcb|sch|pro)$/i, "");
export const leaf = (path) => path.split("/").at(-1);
export function ignored(path) {
  return /(^|[\\/])(__MACOSX|\.git|node_modules|[^\\/]*-backups|\.kicad_backup)([\\/]|$)|(^|[\\/])(\._|~\$|_autosave-)/i.test(
    path,
  );
}
export function normalize(name) {
  const parts = [];
  for (const segment of name.replaceAll("\\", "/").split("/")) {
    if (!segment || segment === ".") continue;
    if (segment === "..") {
      if (!parts.length) return "";
      parts.pop();
    } else parts.push(segment);
  }
  return parts.join("/");
}
export function selectedFiles(files) {
  return Array.from(files, (file) => ({
    name: file.webkitRelativePath || file.name,
    file,
  })).filter(
    ({ name, file }) =>
      !ignored(name) &&
      (isDesign(name) ||
        isModel(name) ||
        isDrawingSheet(name) ||
        (!file.webkitRelativePath && isArchive(name))),
  );
}

// Capture all drag entries synchronously while the browser exposes the payload.
// Directory readers can return multiple batches, including for large folders.
export async function droppedFiles(transfer) {
  const entries = Array.from(transfer.items || [], (item) =>
    item.webkitGetAsEntry?.(),
  ).filter(Boolean);
  if (!entries.some((e) => e.isDirectory)) return selectedFiles(transfer.files);
  const selected = [];
  async function visit(entry, parent = "") {
    const name = parent + entry.name;
    if (ignored(name)) return;
    if (entry.isFile) {
      if (
        isDesign(name) ||
        isModel(name) ||
        isDrawingSheet(name) ||
        (!parent && isArchive(name))
      ) {
        const file = await new Promise((resolve, reject) =>
          entry.file(resolve, reject),
        );
        selected.push({ name, file });
      }
    } else if (entry.isDirectory) {
      const reader = entry.createReader();
      while (true) {
        const batch = await new Promise((resolve, reject) =>
          reader.readEntries(resolve, reject),
        );
        if (!batch.length) break;
        for (const child of batch) await visit(child, name + "/");
      }
    }
  }
  for (const entry of entries) await visit(entry);
  return selected;
}
