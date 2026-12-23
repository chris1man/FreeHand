// Check the four version strings agree, then build the Windows installer with the project's own `dist` script.
// It does not stop a running Freehand: quit the desktop app before running it, or its files stay locked.
const fs = require("node:fs");
const path = require("node:path");
const { execFileSync } = require("node:child_process");

const root = path.join(__dirname, "..", "..");
const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
const versions = {
  "src/freehand/__init__.py": read("src/freehand/__init__.py").match(/__version__ = "([^"]+)"/)?.[1],
  "src/freehand/runtime/agent.py": read("src/freehand/runtime/agent.py").match(/^VERSION = "([^"]+)"/m)?.[1],
  "desktop/package.json": JSON.parse(read("desktop/package.json")).version,
  "desktop/package-lock.json": JSON.parse(read("desktop/package-lock.json")).version,
};
const distinct = new Set(Object.values(versions));
if (distinct.size !== 1) {
  console.error("Versions disagree:", versions);
  process.exit(1);
}
console.log(`Building Freehand ${[...distinct][0]} for Windows x64`);
// `dist` already builds the Windows target from package.json; no extra flag is passed to electron-builder.
execFileSync("npm", ["run", "dist"], { cwd: path.join(__dirname, ".."), stdio: "inherit",
  shell: process.platform === "win32" });
