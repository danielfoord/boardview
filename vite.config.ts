import { defineConfig } from "vite";

// `PORT=1450` for a second one next to the first.
const port = Number(process.env.PORT ?? 1440);

// https://tauri.app/start/frontend/vite/
export default defineConfig({
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: { target: "safari17.5" },
});
