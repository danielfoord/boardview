// Gives a net another name wherever it is used. What changes is listed while the name is typed.

import { invoke } from "@tauri-apps/api/core";
import { counted } from "../buses.ts";
import { plain } from "../labels.ts";
import { type About, namesOf, type Preview, told, whereOf } from "../renaming.ts";
import { dialogOpen } from "./ask.ts";
import { onRename } from "./detail.ts";
import { $, el } from "./dom.ts";
import { change } from "./edit.ts";
import { notice } from "./notice.ts";
import { button } from "./props.ts";
import { page, panes, shown } from "./shown.ts";

/** The user has stopped typing for this long, in milliseconds. */
const PAUSE = 150;

/** For the net of what is selected. */
export async function openRename(): Promise<void> {
  const tab = shown, where = whereOf(tab.selectedIn === panes.board ? null : panes.schematic.doc, tab.selection);
  if (dialogOpen() || !page.canEdit || !tab.project?.sheets.length) return;
  if (tab.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  if (!where) return notice("Select a wire, a label or a net first.");
  let about: About;
  try {
    about = await invoke<About>("net_at", { project: tab.path, ...where });
  } catch (e) {
    return notice(String(e), tab);
  }
  if (tab !== shown || dialogOpen()) return;
  const names = namesOf(about);
  if (!names.length) return notice(`${plain(about.name)} has no name of its own. Put a label on it first.`);

  const sheets = tab.project.sheets, titleOf = (place: string) => sheets.find((s) => s.path === place)?.title ?? "";
  const box = el("dialog", { class: "dialog rename-net", "aria-labelledby": "rename-title" }) as HTMLDialogElement, why = el("p", { class: "why", role: "alert" }), says = el("div", { class: "told" });
  const which = el("select", { "aria-label": "The name to change" }, ...names.map((n) => el("option", { value: n }, n))) as HTMLSelectElement;
  // The one that was clicked, or else the one that the net is called after.
  which.value = names.find((n) => [...about.said, ...about.buses].some((s) => s.id === where.id && s.place === where.sheet && plain(s.text) === n)) ?? names[0]!;
  const name = Object.assign(el("input", { "aria-label": "New name", autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, { value: which.value }), go = el("button", { class: "primary", disabled: "" }, "Rename") as HTMLButtonElement;
  const wanted = () => ({ project: tab.path, net: about.net, text: which.value, to: name.value });
  let turn = 0, later: ReturnType<typeof setTimeout> | undefined;
  const look = async () => {
    const mine = ++turn;
    try {
      const all = told(await invoke<Preview>("preview_rename", wanted()), name.value, titleOf);
      if (mine !== turn) return;
      why.textContent = "";
      says.replaceChildren(...all.flatMap(({ title, lines }) => [el("h3", {}, title), el("ul", {}, ...lines.map((l) => el("li", {}, l)))]));
      go.disabled = !all.length;
    } catch (e) {
      if (mine !== turn) return;
      why.textContent = String(e);
      says.replaceChildren();
    }
  };
  const soon = () => {
    // Until it is known what it does it can't be done.
    go.disabled = true;
    turn++;
    clearTimeout(later);
    later = setTimeout(look, PAUSE);
  };
  name.addEventListener("input", soon);
  which.addEventListener("change", () => ((name.value = which.value), name.select(), soon()));
  const rows = el("div", { class: "rows" }, ...(names.length > 1 ? [el("span", {}, "Name to change"), which] : []), el("span", {}, "New name"), name);
  const form = el("form", {}, rows, why, says, el("div", { class: "actions" }, button("Cancel", {}, () => box.close()), go));
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (go.disabled) return;
    why.textContent = await change(tab, "rename_net", wanted());
    if (!why.textContent) box.close();
  });
  box.addEventListener("close", () => (clearTimeout(later), box.remove()));
  box.append(el("h2", { id: "rename-title" }, `Rename the ${about.is_bus ? "Bus" : "Net"} ${plain(about.name)}`), el("p", { class: "muted" }, about.is_bus ? `It has ${counted(about.members)}. They get other names with it, and all stay connected.` : `It has ${about.pins === 1 ? "one pin" : `${about.pins} pins`}. All of them stay connected.`), form);
  $("body").append(box);
  box.showModal();
  name.select();
}
onRename(() => void openRename());
