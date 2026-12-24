// Starts the page.

import { emit, listen } from "@tauri-apps/api/event";
import "./ui/commands.ts";
import { type Asked, openLinks } from "./ui/folder.ts";
import { flip, showLayout } from "./ui/layout.ts";
import { shown } from "./ui/shown.ts";

showLayout(shown.layout);
flip(false);
void listen<Asked[]>("open-links", ({ payload }) => void openLinks(payload)).then(() => emit("ready"));
