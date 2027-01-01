// Offers to get KiCad's libraries where there are none, says what that takes, and shows how far it is.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { $, el, log } from "./dom.ts";
import { page } from "./shown.ts";

/** As fetch.rs has it. */
interface Kicads {
  there: boolean;
  /** The version that BoardView has got itself. */
  fetched: string | null;
  version: string;
  from: string;
  /** In bytes. */
  download: number;
  onDisk: number;
  symbols: number;
  footprints: number;
  folder: string;
}

const button = (text: string, set: Record<string, string>, then: () => void): HTMLButtonElement => {
  const b = el("button", { type: "button", ...set }, text) as HTMLButtonElement;
  b.addEventListener("click", then);
  return b;
};
const megabytes = (bytes: number) => `${Math.round(bytes / 1e6).toLocaleString("en-GB")} MB`;
const number = (n: number) => n.toLocaleString("en-GB");

/** What to show where libraries are listed: nothing if KiCad's are there. `then` is called once they have come. */
export async function offerOfKicads(then: () => void): Promise<HTMLElement[]> {
  const it = await invoke<Kicads>("kicads").catch((e) => void log(`error: ${e}`));
  if (!it || !page.canEdit || (it.there && (!it.fetched || it.fetched === it.version))) return [];
  const text = it.there ? `KiCad's libraries are those of version ${it.fetched}.` : "KiCad's own libraries aren't on this computer. They have most common parts.";
  return [el("div", { class: "offer" }, el("span", { class: "grow" }, text), button(it.there ? `Get ${it.version}…` : "Get Them…", { class: "small" }, () => void getKicads(it).then((come) => come && then())))];
}

/** Asks first. True if they are there in the end. */
function getKicads(it: Kicads): Promise<boolean> {
  return new Promise((resolve) => {
    const box = el("dialog", { class: "dialog fetching", "aria-labelledby": "fetching-title" }) as HTMLDialogElement;
    const bar = Object.assign(el("progress", { max: "100", "aria-label": "How far it is" }) as HTMLProgressElement, { hidden: true }), why = el("p", { class: "why", role: "alert" });
    let busy = false, come = false;
    const fetch = async () => {
      busy = ok.disabled = true;
      why.textContent = "";
      bar.hidden = false;
      bar.value = 0;
      const stop = await listen<number>("fetching", (e) => {
        bar.value = e.payload;
        ok.textContent = `Getting Them… ${e.payload} %`;
      });
      try {
        come = await invoke<boolean>("fetch_kicads");
      } catch (e) {
        why.textContent = String(e);
      }
      stop();
      busy = ok.disabled = false;
      bar.hidden = true;
      ok.textContent = "Try Again";
      if (!why.textContent) box.close();
    };
    const cancel = () => (busy ? void invoke("stop_fetching") : box.close());
    const ok = button("Get Them", { class: "primary", autofocus: "" }, () => void fetch());
    box.append(
      el("h2", { id: "fetching-title" }, "KiCad's Libraries"),
      el("p", {}, `${number(it.symbols)} symbols and ${number(it.footprints)} footprints, made by KiCad's librarians. BoardView gets version ${it.version} from ${it.from.replace("https://", "")}, and checks that it is what it should be.`),
      el("p", {}, `It is ${megabytes(it.download)} to download, and takes ${megabytes(it.onDisk)} on the disk, in`),
      el("p", { class: "path" }, it.folder),
      el("p", { class: "muted" }, "Their licence is CC-BY-SA 4.0, which asks nothing of what you design with them. It comes with them. 3D models don't."),
      bar,
      why,
      el("div", { class: "actions" }, button("Cancel", {}, cancel), ok),
    );
    box.addEventListener("cancel", (e) => {
      e.preventDefault();
      cancel();
    });
    box.addEventListener("close", () => {
      box.remove();
      resolve(come);
    });
    $("body").append(box);
    box.showModal();
  });
}
