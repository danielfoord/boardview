// Has KiCad judge what BoardView's library writes: `npm run referee`, or `npm run referee -- <folder>...` for other
// projects than the examples. It needs KiCad 10, and changes none of the projects. The work is in referee.py.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";

const repo = fileURLToPath(new URL("..", import.meta.url));
// KiCad's own Python, with its command line. On Linux both are the system's.
const mac = "/Applications/KiCad/KiCad.app/Contents", windows = "C:\\Program Files\\KiCad\\10.0\\bin";
const [python, cli] = {
  darwin: [`${mac}/Frameworks/Python.framework/Versions/Current/bin/python3`, `${mac}/MacOS/kicad-cli`],
  win32: [`${windows}\\python.exe`, `${windows}\\kicad-cli.exe`],
}[process.platform] ?? ["python3", "kicad-cli"];

function run(command, ...args) {
  const { status, error } = spawnSync(command, args, { cwd: repo, stdio: "inherit" });
  if (error) console.error(`${command}: ${error.message}`);
  if (status !== 0) process.exit(status ?? 1);
}

const version = spawnSync(cli, ["version"], { encoding: "utf8" }).stdout?.trim();
if (!version?.startsWith("10.")) {
  console.error(version ? `This needs KiCad 10, not ${version}.` : `This needs KiCad 10. There is no ${cli}.`);
  process.exit(1);
}
const folders = process.argv.slice(2);
for (const folder of folders) if (!existsSync(folder)) throw new Error(`There is no ${folder}`);
run("cargo", "build", "--locked", "--release", "--manifest-path", "src-tauri/Cargo.toml", "-p", "kicad", "--example", "referee");
run(python, "-I", "scripts/referee.py", `src-tauri/target/release/examples/referee${process.platform === "win32" ? ".exe" : ""}`, cli, ...(folders.length ? folders : ["examples"]));
