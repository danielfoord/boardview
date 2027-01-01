// Finding and making things in the window, and the log.

import { invoke } from "@tauri-apps/api/core";

export const $ = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
export const mac = navigator.platform.startsWith("Mac");
export const log = (message: string) => void invoke("log", { message });
addEventListener("error", (e) => log(`error: ${e.message}`));
addEventListener("unhandledrejection", (e) => log(`error: ${e.reason}`));

/** Text is only ever set as text: it comes out of files. */
export function el(tag: string, set: Record<string, string> = {}, ...inside: (Node | string)[]): HTMLElement {
  const e = document.createElement(tag);
  for (const [name, value] of Object.entries(set)) e.setAttribute(name, value);
  e.append(...inside);
  return e;
}

/** A picture for a button, from the lines of its path. */
export function icon(path: string): SVGSVGElement {
  const make = (tag: string, set: Record<string, string>) => {
    const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(set)) e.setAttribute(name, value);
    return e;
  };
  const svg = make("svg", { viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "1.8", "stroke-linecap": "round", "stroke-linejoin": "round", "aria-hidden": "true" }) as SVGSVGElement;
  svg.append(make("path", { d: path }));
  return svg;
}

/** JobView's mark, for a button that opens it. It is in index.html. */
export function jobviewMark(): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", "#jobview");
  svg.append(use);
  return svg;
}
