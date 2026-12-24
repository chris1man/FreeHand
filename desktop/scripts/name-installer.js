// Tauri names the NSIS installer after the product and architecture; the Windows Beta keeps the name the release
// notes and the update check already use: <product>-Beta-Setup-<version>.exe (Freehandt-Beta-Setup-...).
const fs = require("node:fs");
const path = require("node:path");

const desktop = path.join(__dirname, "..");
const version = JSON.parse(fs.readFileSync(path.join(desktop, "package.json"), "utf8")).version;
const product = JSON.parse(fs.readFileSync(path.join(desktop, "src-tauri", "tauri.conf.json"), "utf8"))
  .productName;
const folder = path.join(desktop, "src-tauri", "target", "release", "bundle", "nsis");
if (!fs.existsSync(folder)) {
  console.error(`No NSIS output in ${folder}`);
  process.exit(1);
}
const built = fs.readdirSync(folder).find((name) => name.endsWith("-setup.exe"));
if (!built) {
  console.error(`No NSIS installer found in ${folder}`);
  process.exit(1);
}
const wanted = `${product}-Beta-Setup-${version}.exe`;
const target = path.join(folder, wanted);
if (built !== wanted) fs.renameSync(path.join(folder, built), target);
console.log(`Windows installer: ${target}`);
