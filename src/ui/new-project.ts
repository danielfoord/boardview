// Making a new project, an empty one or a copy of another.

import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { dialogOpen } from "./ask.ts";
import { $, el, log } from "./dom.ts";
import { openMade } from "./folder.ts";
import { button } from "./props.ts";
import { shown, tabs } from "./shown.ts";

const EMPTY = "", OTHER = "\u0000other";
const above = (path: string) => path.replace(/[\\/][^\\/]*$/, "") || "/";
/** The last folders of a long path. */
const shortened = (path: string) => path.replace(/^.*?((?:[\\/][^\\/]+){2})$/, (all, last: string) => (all === last ? all : `…${last}`));
const count = (n: number, one: string) => `${n.toLocaleString("en-GB")} ${one}${n === 1 ? "" : "s"}`;
const size = (bytes: number) => (bytes < 1e6 ? `${Math.ceil(bytes / 1e3).toLocaleString("en-GB")} kB` : `${(bytes / 1e6).toLocaleString("en-GB", { maximumFractionDigits: 1 })} MB`);

/** Beside what is open, or what was open last. */
async function usual(): Promise<string> {
  if (shown.folder) return shown.folder.projects.some((p) => !p.folder) ? above(shown.folder.path) : shown.folder.path;
  const [last] = await invoke<{ path: string }[]>("recent_folders").catch(() => []);
  return last ? above(last.path) : "";
}

export async function openNewProject(): Promise<void> {
  if (dialogOpen()) return;
  let folder = await usual(), like = EMPTY, turn = 0;
  if (dialogOpen()) return;
  const box = el("dialog", { class: "dialog new-project", "aria-labelledby": "new-title" }) as HTMLDialogElement, form = el("form"), why = el("p", { class: "why", role: "alert" });
  const name = el("input", { id: "new-name", autocomplete: "off", spellcheck: "false", autofocus: "" }) as HTMLInputElement;
  const own = Object.assign(el("input", { type: "checkbox" }) as HTMLInputElement, { checked: true });
  const where = el("span", { class: "name grow" }), says = el("p", { class: "muted says" }), copies = el("p", { class: "muted says" });
  const known = [...new Map([shown, ...tabs].flatMap((t) => t.folder?.projects ?? []).map((p) => [p.path, p])).values()];
  const from = el("select", { id: "new-from" },
    el("option", { value: EMPTY }, "An empty project"),
    ...(known.length ? [el("optgroup", { label: "A copy of" }, ...known.map((p) => el("option", { value: p.path }, p.folder ? `${p.name} (${p.folder})` : p.name)))] : []),
    el("option", { value: OTHER }, known.length ? "Another project…" : "A copy of a project…"),
  ) as HTMLSelectElement;

  const show = () => {
    const slash = folder.includes("\\") ? "\\" : "/", called = name.value.trim() || "…";
    // All of it is below, with the name.
    where.textContent = folder ? shortened(folder) : "No folder chosen yet";
    why.textContent = "";
    where.title = folder;
    says.textContent = folder ? `Makes ${[folder === "/" ? "" : folder, ...(own.checked ? [called] : []), `${called}.kicad_pro`].join(slash)}` : "";
  };
  const choose = async () => {
    const chosen = await open({ directory: true, title: "Where the project goes", ...(folder && { defaultPath: folder }) });
    if (chosen) folder = chosen;
    show();
  };
  from.addEventListener("change", async () => {
    if (from.value === OTHER) {
      const file = await open({ title: "A project to copy (.kicad_pro)", ...(folder && { defaultPath: folder }), filters: [{ name: "KiCad projects", extensions: ["kicad_pro"] }] });
      if (file && ![...from.options].some((o) => o.value === file)) from.lastElementChild!.before(el("option", { value: file, title: file }, file.replace(/^.*[\\/]|\.kicad_pro$/g, "")));
      from.value = file ?? like;
    }
    like = from.value;
    const mine = ++turn;
    copies.textContent = why.textContent = "";
    if (!like) return;
    try {
      const { files, bytes } = await invoke<{ files: number; bytes: number }>("about_template", { path: like });
      if (mine === turn) copies.textContent = `Copies ${count(files, "file")}, ${size(bytes)}: everything in its folder but backups, hidden files and other projects.`;
    } catch (e) {
      if (mine === turn) why.textContent = String(e);
    }
  });
  name.addEventListener("input", show);
  own.addEventListener("change", show);
  form.append(
    el("div", { class: "rows" },
      el("label", { for: "new-name" }, "Name"), name,
      el("span", {}, "In"), el("span", { class: "cell" }, where, button("Choose…", { class: "small" }, () => void choose())),
      el("span"), el("label", { class: "check" }, own, "A folder of its own, with the name of the project"),
      el("label", { for: "new-from" }, "Start with"), from,
    ),
    says, copies, why,
    el("div", { class: "actions" }, button("Cancel", {}, () => box.close()), el("button", { class: "primary" }, "Make")),
  );
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (!folder) return void (why.textContent = "Choose a folder for it first.");
    try {
      const project = await invoke<string>("new_project", { folder, name: name.value.trim(), ownFolder: own.checked, like: like || null });
      log(`made a project${like ? " like another" : ""}`);
      box.close();
      await openMade(project);
    } catch (e) {
      why.textContent = String(e);
    }
  });
  box.addEventListener("close", () => box.remove());
  box.append(el("h2", { id: "new-title" }, "New project"), form);
  show();
  $("body").append(box);
  box.showModal();
}
