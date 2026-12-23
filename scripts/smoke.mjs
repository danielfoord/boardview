// Starts a built app with the example, and fails unless its window reads and draws it, and does so again after a file
// was saved.
//   node scripts/smoke.mjs <program> [screenshot.png]
import { spawn, spawnSync } from "node:child_process";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const [program, shot] = process.argv.slice(2);
const dir = mkdtempSync(join(tmpdir(), "boardview-"));
cpSync(fileURLToPath(new URL("../examples", import.meta.url)), join(dir, "boards"), { recursive: true });
const sheet = join(dir, "boards", "night-light", "channel.kicad_sch");
const original = readFileSync(sheet, "utf8");
const app = spawn(program, [join(dir, "boards")], { env: { ...process.env, BOARDVIEW_DATA: join(dir, "data") }, stdio: ["ignore", "inherit", "pipe"] });
let output = "", ended;
app.stderr.on("data", (d) => (output += d));
app.on("error", (e) => (ended = e.message));
app.on("exit", (code, signal) => (ended ??= `exit ${code ?? signal}`));

const shown = () => output.split("[boardview] showing night-light · 9 parts · 9 nets · 2 copper layers · 3 sheets\n").length - 1;
const until = async (times) => {
  for (let i = 0; i < 240 && shown() < times && !ended; i++) await sleep(250);
  return shown() >= times;
};
let wrong = (await until(1)) ? "" : "the window did not show the example";
if (!wrong) {
  await sleep(1500); // The app looks at the files once a second.
  writeFileSync(sheet, original.replaceAll('"330"', '"470"'));
  if (!(await until(2))) wrong = "a saved file was not read again";
}

const powershell = `Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
[System.Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
$b.Save("${shot}")`;
const [tool, args] = {
  darwin: ["screencapture", ["-x", shot]],
  win32: ["powershell", ["-NoProfile", "-Command", powershell]],
  linux: ["import", ["-window", "root", shot]],
}[process.platform];
if (shot) {
  await sleep(3000); // to draw it
  if (spawnSync(tool, args, { stdio: "inherit" }).status !== 0) console.warn("no screenshot");
}

if (!wrong && /error:|not shown|problems:/.test(output)) wrong = "the page reported a problem";
if (!wrong && ended) wrong = "the app ended early";
const files = JSON.parse(readFileSync(join(dir, "data", "settings.json"), "utf8"));
if (!wrong && !files.project?.endsWith("night-light.kicad_pro")) wrong = "the project was not remembered";
app.kill();
rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
console.log(output.trim());
if (wrong) {
  console.error(`error: ${wrong} (${ended ?? "still running"})`);
  process.exit(1);
}
console.log("ok: the app starts, shows the example, and reads it again after a change");
process.exit(0);
