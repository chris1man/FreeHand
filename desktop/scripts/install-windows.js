// Replacing an installed Freehandt on Windows: the running service and window keep freehand.exe and the shell
// executable locked, so Windows keeps the old bytes while the rest is replaced (new page, old service). This
// closes the service when it is idle, closes the app, runs the installer and starts Freehandt again.
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const desktop = path.join(__dirname, "..");
const version = JSON.parse(fs.readFileSync(path.join(desktop, "package.json"), "utf8")).version;
const installer = path.join(desktop, "src-tauri", "target", "release", "bundle", "nsis",
  `Freehandt-Beta-Setup-${version}.exe`);
const app = path.join(process.env.LOCALAPPDATA || "", "Freehandt", "freehand-desktop.exe");

async function closeService() {
  const home = process.env.FREEHAND_HOME || path.join(os.homedir(), ".freehand");
  let info;
  try { info = JSON.parse(fs.readFileSync(path.join(home, "web.json"), "utf8")); } catch { return; }
  const url = new URL(info.url);
  const token = url.searchParams.get("token");
  const headers = { Authorization: `Bearer ${token}` };
  try {
    const health = await (await fetch(`${url.origin}/api/ping`, { headers, signal: AbortSignal.timeout(3000) })).json();
    if (health.busy) throw new Error("The local service is running a task; finish it before updating.");
    await fetch(`${url.origin}/api/shutdown`, { method: "POST", headers: { ...headers, "Content-Type": "application/json" },
      body: "{}", signal: AbortSignal.timeout(5000) }).catch(() => {});
  } catch (error) {
    if (error.message.includes("finish it")) throw error;
    // no service answering: nothing to close
  }
}

async function main() {
  if (process.platform !== "win32") throw new Error("This helper installs the Windows build only.");
  if (!fs.existsSync(installer)) throw new Error(`No installer at ${installer}; run npm run dist first.`);
  await closeService();
  // the window, and any service a shutdown could not answer, still hold the files
  for (const name of ["freehand-desktop.exe", "freehand.exe"]) {
    spawnSync("taskkill", ["/IM", name, "/F"], { stdio: "ignore" });
  }
  await new Promise((resolve) => setTimeout(resolve, 800));
  const result = spawnSync(installer, ["/S"], { stdio: "inherit" });
  if (result.status !== 0) throw new Error(`The installer exited with status ${result.status}`);
  console.log(`Installed Freehandt ${version}`);
  if (fs.existsSync(app)) spawnSync("cmd", ["/c", "start", "", app], { stdio: "ignore", detached: true });
}

main().catch((error) => { console.error(error.message); process.exitCode = 1; });
