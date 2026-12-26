// npm runs scripts through cmd.exe on Windows, where VAR=value command is not valid syntax. The smoke run uses
// the debug binary (laid out by `npm run app`): it loads the page against a temp profile, reports and quits.
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");

const name = process.platform === "win32" ? "freehand-desktop.exe" : "freehand-desktop";
const binary = process.argv[2]
  || path.join(__dirname, "..", "src-tauri", "target", "debug", name);
if (!fs.existsSync(binary)) {
  console.error(`No desktop binary at ${binary}. Build it first: npm run app`);
  process.exit(1);
}
const result = spawnSync(binary, [], {
  env: { ...process.env, FREEHAND_DESKTOP_SMOKE: "1" }, stdio: "inherit", timeout: 90000,
});
if (result.error) throw result.error;
process.exitCode = result.status ?? 1;
