// What JobView knows of the selected component.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { factsOf, type JobviewComponent } from "../jobview.ts";
import { el, jobviewMark, log } from "./dom.ts";
import { notice } from "./notice.ts";

/** Apps get links only on macOS. */
const hasLinks = navigator.userAgent.includes("Mac");

/** A place in the panel that fills once JobView's project has been read. It stays empty without one. */
export function jobviewFacts(board: string, reference: string, facts: (list: [string, string | undefined][]) => HTMLElement): HTMLElement {
  const host = el("div", {}), head = el("h3", { class: "head" }, "JobView");
  invoke<JobviewComponent | null>("jobview_component", { board, reference }).then(
    (found) => {
      if (!found) return;
      host.append(head, facts(factsOf(found)));
      log(`JobView: ${reference} is ${found.parts.map((p) => p.name).join(" or ") || "unknown"}`);
      const [part] = found.parts;
      if (!hasLinks || !part || found.parts.length > 1) return;
      const open = el("button", { class: "small" }, jobviewMark(), "Open in JobView");
      open.addEventListener("click", () => invoke("show_in_jobview", { project: found.project, part: part.key }).catch((e) => notice(String(e))));
      host.append(el("div", { class: "pins" }, open));
    },
    (why) => host.append(head, el("p", { class: "pins muted" }, `The project can't be read. ${String(why).split("\n")[0]}`)),
  );
  return host;
}

/** Calls back when parts or works orders have changed. */
export const onJobviewChange = (then: () => void) => void listen("jobview-changed", then);
