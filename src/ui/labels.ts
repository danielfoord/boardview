// Asks what a label is to be, and has it hang on the pointer. What there is to choose is in ../labels.ts.

import { invoke } from "@tauri-apps/api/core";
import { counted, looksLikeBus } from "../buses.ts";
import { doubt, Labels, type Names, offers, raised, type Reach, REACHES, shapeFor, SHAPES } from "../labels.ts";
import { dialogOpen } from "./ask.ts";
import { paste } from "./clipboard.ts";
import { $, el } from "./dom.ts";
import { change } from "./edit.ts";
import { onLabelChange } from "./label-fields.ts";
import { notice } from "./notice.ts";
import { offered } from "./offers.ts";
import { button } from "./props.ts";
import { panes, shown } from "./shown.ts";

/** What was chosen the last time. */
const last = { shapes: {} as Partial<Record<Reach, string>>, counts: true };

const radio = (name: string, value: string, label: string, title: string) => {
  const input = el("input", { type: "radio", name, value }) as HTMLInputElement;
  return { input, row: el("label", { title }, input, label) };
};

export async function openLabel(reach: Reach): Promise<void> {
  const tab = shown, pane = panes.schematic, { doc } = pane;
  if (!doc) return;
  if (tab.mine) return notice("This is the version on the disk. Go back to yours to change something.");
  let names: Names;
  try {
    names = await invoke<Names>("net_names", { project: tab.path });
  } catch (e) {
    return notice(String(e), tab);
  }
  if (tab !== shown || pane.doc !== doc || dialogOpen()) return;

  const box = el("dialog", { class: "dialog label", "aria-labelledby": "label-title" }) as HTMLDialogElement, why = el("p", { class: "why", role: "alert" }), mind = el("p", { class: "muted mind" });
  const name = el("input", { "aria-label": "Name", autocomplete: "off", spellcheck: "false" }) as HTMLInputElement, shape = el("select", { "aria-label": "Shape" }) as HTMLSelectElement;
  const counts = Object.assign(el("input", { type: "checkbox" }) as HTMLInputElement, { checked: last.counts }), next = el("span");
  const kinds = REACHES.map(([value, label, about]) => radio("reach", value, label, about)), shapes = [el("span", {}, "Shape"), shape], goesUp = el("label", { class: "check" }, counts, next);
  const list = offered(name, (typed) => offers(names, reach, doc.path, typed), "Names that there are");
  let turn = 0;
  /** What would be in it, if that is the name of a bus. */
  const sayBus = async () => {
    const mine = ++turn, typed = name.value;
    if (reach === "class" || !looksLikeBus(typed)) return;
    const members = await invoke<string[]>("members_of", { project: tab.path, name: typed }).catch(() => []);
    if (mine === turn && members.length) mind.textContent = `The name of a bus with ${counted(members)}. Put it on a bus. ${mind.textContent}`;
  };
  const say = () => {
    const up = reach === "class" ? null : raised(name.value.trim());
    goesUp.style.visibility = up ? "" : "hidden";
    next.textContent = `The next one is ${up ?? ""}`;
    mind.textContent = doubt(names, { reach, text: name.value }, doc.path);
    void sayBus();
    why.textContent = "";
  };
  const show = () => {
    for (const s of shapes) s.hidden = !SHAPES[reach].length;
    shape.replaceChildren(...SHAPES[reach].map(([value, label]) => el("option", { value }, label)));
    shape.value = shapeFor(reach, last.shapes[reach] ?? "");
    list.fill();
    say();
  };
  for (const { input } of kinds) {
    input.checked = input.value === reach;
    input.addEventListener("change", () => ((reach = input.value as Reach), show()));
  }
  name.addEventListener("input", say);
  name.addEventListener("taken", say);

  const form = el("form", {}, el("div", { class: "choice", role: "radiogroup", "aria-label": "Where the name counts" }, ...kinds.map((k) => k.row)), el("div", { class: "rows" }, el("span", {}, "Name"), name, el("span"), list.list, ...shapes), mind, goesUp, why, el("div", { class: "actions" }, button("Cancel", {}, () => box.close()), el("button", { class: "primary" }, "Place")));
  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    const all = new Labels({ reach, text: name.value.trim(), shape: shape.value }, counts.checked && reach !== "class", (label) => invoke<string>("new_label", { project: tab.path, label }));
    try {
      const first = await all.first();
      if (shape.value) last.shapes[reach] = shape.value;
      last.counts = counts.checked;
      box.close();
      if (tab === shown && pane.doc === doc) await paste(first, pane, () => all.next());
    } catch (e) {
      why.textContent = String(e);
    }
  });
  box.addEventListener("close", () => box.remove());
  box.append(el("h2", { id: "label-title" }, "Place a Label"), form);
  show();
  $("body").append(box);
  box.showModal();
  name.focus();
}

onLabelChange((tab, file, id, label) => change(tab, "set_label", { file, id, label }));
