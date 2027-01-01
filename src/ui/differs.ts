// What the details of a part say if its library has another one by now.

import { invoke } from "@tauri-apps/api/core";
import type { Row } from "../renew.ts";
import { el } from "./dom.ts";
import { canChange } from "./fields.ts";
import { shown } from "./shown.ts";

/** What was found out about a part, as long as nothing changes. */
let known = { project: null as unknown, of: new Map<string, Promise<Row[]>>() };
let open = (_ids: string[]): void => {};
export const onRenew = (then: typeof open): void => void (open = then);

/** For the details of a part: whether it is as in its library. */
export function libraryFacts(key: string, ids: string[]): HTMLElement[] {
  if (!canChange() || !ids.length) return [];
  const tab = shown, host = el("div", { class: "renews" });
  if (known.project !== tab.project) known = { project: tab.project, of: new Map() };
  const asked = known.of.get(key) ?? invoke<Row[]>("compare_parts", { project: tab.path, ids }).catch(() => []);
  known.of.set(key, asked);
  void asked.then((rows) => {
    const other = rows.filter((r) => r.changes.length);
    if (!other.length) return;
    const what = [...new Set(other.map((r) => (r.symbol ? "symbol" : "footprint")))].sort();
    const update = el("button", { type: "button", class: "small" }, "Update…");
    update.addEventListener("click", () => open(other.flatMap((r) => r.ids)));
    host.replaceChildren(el("span", {}, `Its ${what.join(" and its ")} ${what.length > 1 ? "differ" : "differs"} from the library.`), update);
  });
  return [host];
}
