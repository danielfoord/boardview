// Taking nets out of a bus, entries by themselves, and names for groups of nets. What there is to know is in ../buses.ts.

import { invoke } from "@tauri-apps/api/core";
import { entry } from "../acts.ts";
import { bundle, busOf, type Group, groupsFrom, type Inside, left, placesOf } from "../buses.ts";
import { plain } from "../labels.ts";
import { dialogOpen } from "./ask.ts";
import { onTakeOut } from "./bus-detail.ts";
import { paste } from "./clipboard.ts";
import { $, el } from "./dom.ts";
import { change } from "./edit.ts";
import { notice } from "./notice.ts";
import { button } from "./props.ts";
import { page, panes, shown } from "./shown.ts";

function dialog(name: string, title: string, ...inner: HTMLElement[]): HTMLDialogElement {
  const box = el("dialog", { class: `dialog ${name}`, "aria-labelledby": `${name}-title` }, el("h2", { id: `${name}-title` }, title), ...inner) as HTMLDialogElement;
  box.addEventListener("close", () => box.remove());
  $("body").append(box);
  box.showModal();
  return box;
}

/** Asks which, and has them hang on the pointer with their entries, wires and labels. */
export async function openOut(): Promise<void> {
  const tab = shown, pane = panes.schematic, { doc } = pane, where = busOf(doc, tab.selection);
  if (tab.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  if (!doc || !where) return notice("Select a bus first, or the label of one.");
  let inside: Inside;
  try {
    inside = await invoke<Inside>("bus_at", { project: tab.path, ...where });
  } catch (e) {
    return notice(String(e), tab);
  }
  if (tab !== shown || pane.doc !== doc || dialogOpen()) return;
  const first = new Set(left(inside)), why = el("p", { class: "why", role: "alert" });
  const all = inside.members.map((m) => ({ ...m, box: Object.assign(el("input", { type: "checkbox" }) as HTMLInputElement, { checked: first.has(m.name) }) }));
  const row = (m: (typeof all)[number]) => el("li", {}, el("label", {}, m.box, el("span", { class: "name" }, plain(m.name)), el("span", { class: "muted" }, [m.is_out ? "Has a label here" : "", placesOf(m)].filter(Boolean).join(" · "))));
  const set = (on: boolean) => button(on ? "All" : "None", {}, () => (all.forEach((m) => (m.box.checked = on)), say())), go = el("button", { class: "primary" }, "Place") as HTMLButtonElement;
  const say = () => void (go.disabled = !all.some((m) => m.box.checked));
  const form = el("form", {}, el("ul", { class: "nets" }, ...all.map(row)), why, el("div", { class: "actions" }, set(true), set(false), el("span", { class: "grow" }), button("Cancel", {}, () => box.close()), go));
  const box = dialog("bus-out", `Take Nets out of ${plain(inside.said[0]!.text)}`, el("p", { class: "muted" }, "Each gets an entry on the bus, a wire and a label."), form);
  form.addEventListener("change", say);
  say();
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const names = all.filter((m) => m.box.checked).map((m) => m.name);
    try {
      const text = await invoke<string>("out_of_bus", { project: tab.path, names });
      box.close();
      if (tab === shown && pane.doc === doc) await paste(bundle(text, names), pane, null);
    } catch (e) {
      why.textContent = String(e);
    }
  });
}
onTakeOut(() => void openOut());

/** Entries one after the other. */
export const placeEntries = (): void => {
  const next = async () => ({ text: entry([0, 0]), name: "Bus Entry", faces: "across" as const, grip: [0, 0] as [number, number] });
  void next().then((some) => paste(some, panes.schematic, next));
};

/** All groups of the project, to change them. */
export async function openGroups(): Promise<void> {
  const tab = shown;
  if (dialogOpen() || !page.canEdit || !tab.project?.sheets.length) return;
  if (tab.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  let groups: Group[];
  try {
    groups = await invoke<Group[]>("bus_groups", { project: tab.path });
  } catch (e) {
    return notice(String(e), tab);
  }
  if (tab !== shown || dialogOpen()) return;
  const list = el("div", { class: "groups" }), why = el("p", { class: "why", role: "alert" }), field = (label: string, value: string, hint: string) => Object.assign(el("input", { "aria-label": label, autocomplete: "off", spellcheck: "false", placeholder: hint }) as HTMLInputElement, { value });
  const add = (group?: Group) => {
    const name = field("Name of the group", group?.name ?? "", "I2C"), members = field("Nets in it", group?.members.map(plain).join(" ") ?? "", "SDA SCL");
    const row = el("div", { class: "group" }, name, members, button("Remove", { class: "link" }, () => row.remove()));
    list.append(row);
    return name;
  };
  groups.forEach(add);
  if (!groups.length) add();
  const form = el("form", {}, list, button("Add a Group", { class: "link" }, () => add().focus()), why, el("div", { class: "actions" }, button("Cancel", {}, () => box.close()), el("button", { class: "primary" }, "Done")));
  const box = dialog("bus-groups", "Names for Groups of Nets", el("p", { class: "muted" }, "A bus called {I2C} or SENSOR{I2C} has the nets of the group I2C in it. Nets are written with spaces between them, and can be a row such as D[0..7] or another group."), form);
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const rows = [...list.children].map((row) => [...row.querySelectorAll("input")].map((i) => i.value) as [string, string]);
    why.textContent = await change(tab, "set_bus_groups", { groups: groupsFrom(rows) });
    if (!why.textContent) box.close();
  });
  list.querySelector("input")?.focus();
}
