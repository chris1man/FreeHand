"use strict";
// Exercise the Tauri shell's build contracts without building the shell: the manifest, the config and the
// capabilities must agree with each other and with the bridge scripts the pages run.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { createRequire } = require("node:module");

const root = path.resolve(__dirname, "..", "desktop");
const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
const manifest = JSON.parse(read("package.json"));
const config = JSON.parse(read("src-tauri/tauri.conf.json"));
const cargo = read("src-tauri/Cargo.toml");

// No Chromium and no Node runtime of our own: the shell is Tauri over the system's webview.
assert.deepEqual(Object.keys(manifest.devDependencies || {}), ["@tauri-apps/cli"]);
for (const gone of ["electron", "electron-builder", "electron-updater", "semver", "js-yaml"]) {
  assert.equal(manifest.dependencies?.[gone], undefined, gone);
  assert.equal(manifest.devDependencies?.[gone], undefined, gone);
}

// The installed CLI is the one the manifest pins, and it is the same Tauri release as the crate.
const desktopRequire = createRequire(path.join(root, "package.json"));
const cli = desktopRequire("@tauri-apps/cli/package.json");
assert.equal(cli.version, manifest.devDependencies["@tauri-apps/cli"]);
const crate = cargo.match(/^tauri = \{ version = "([^"]+)"/m)?.[1];
assert.equal(crate, cli.version, "the tauri crate and the CLI move together");

// The config keeps the installed app's identity and the bundled CLI's place.
assert.equal(config.productName, "Freehandt");
assert.equal(manifest.productName, config.productName, "the manifest and the Tauri config name the product alike");
assert.equal(config.identifier, "com.microsoft.freehand");
assert.equal(config.version, "../package.json");
assert.equal(config.build.frontendDist, "../ui");
for (const page of ["notice.html", "notice-sound.js", "recovery.html", "recovery.js", "icon.png"]) {
  assert.ok(fs.existsSync(path.join(root, "ui", page)), `missing ui/${page}`);
}
assert.deepEqual(config.bundle.resources, { "../runtime/freehand": "freehand" });
assert.equal(config.bundle.targets, "all");                 // each OS bundles its own formats
assert.equal(config.bundle.windows.webviewInstallMode.type, "downloadBootstrapper");  // the system's WebView2
assert.equal(config.bundle.windows.nsis.installMode, "currentUser");
assert.equal(config.bundle.macOS.hardenedRuntime, true);
assert.equal(config.app.withGlobalTauri, true);
for (const icon of config.bundle.icon) assert.ok(fs.existsSync(path.join(root, "src-tauri", icon)), icon);

// Every command the shell registers has a permission, and exactly one window's capability grants it.
const commands = [...read("src-tauri/build.rs").matchAll(/^\s*"([a-z_]+)",$/gm)].map((match) => match[1]);
assert.ok(commands.length >= 20);
const capabilityFile = (name) => JSON.parse(read(`src-tauri/capabilities/${name}.json`));
const capabilities = fs.readdirSync(path.join(root, "src-tauri", "capabilities"))
  .filter((name) => name.endsWith(".json")).map((name) => capabilityFile(name.replace(/\.json$/, "")));
const slug = (command) => `allow-${command.replace(/_/g, "-")}`;
const owners = new Map();
for (const capability of capabilities) {
  for (const permission of capability.permissions) {
    if (!permission.startsWith("allow-")) continue;
    owners.set(permission, [...(owners.get(permission) || []), capability.identifier]);
  }
}
for (const command of commands) {
  assert.ok(owners.has(slug(command)), `no capability grants ${slug(command)}`);
  assert.equal(owners.get(slug(command)).length, 1, `${slug(command)} is granted to one window only`);
}
for (const permission of owners.keys()) {
  assert.ok(commands.some((command) => slug(command) === permission), `stale permission ${permission}`);
}

// Only the local service's page may reach the shell's commands; the notice and recovery pages stay local.
const main = capabilityFile("main");
assert.deepEqual(main.windows, ["main"]);
assert.deepEqual(main.remote, { urls: ["http://127.0.0.1:*"] });
for (const name of ["notice", "recovery"]) {
  assert.equal(capabilityFile(name).remote, undefined, `${name} is not reachable from a remote page`);
}
assert.deepEqual(capabilityFile("recovery").permissions, ["allow-recovery-choice"]);
assert.ok(capabilityFile("notice").permissions.includes("core:event:default"));

// The bridge scripts call exactly the commands their own window was granted, and nothing else.
const invoked = (file) => [...read(file).matchAll(/invoke\("([a-z_]+)"/g)].map((match) => match[1]);
for (const [file, capability] of [["ui/bridge.js", main], ["ui/notice-bridge.js", capabilityFile("notice")],
  ["ui/recovery-bridge.js", capabilityFile("recovery")]]) {
  const called = invoked(file);
  assert.ok(called.length, `${file} calls no commands`);
  for (const command of called) {
    assert.ok(capability.permissions.includes(slug(command)), `${file}: ${command} is not granted to its window`);
  }
}
assert.ok(invoked("ui/bridge.js").includes("pick_folder") && invoked("ui/bridge.js").includes("restart_service"));
for (const label of ["main", "notice", "recovery"]) {
  assert.ok(new RegExp(`"${label}"`).test(fs.readdirSync(path.join(root, "src-tauri", "src"))
    .map((file) => read(`src-tauri/src/${file}`)).join("\n")), `no window uses the label ${label}`);
}
console.log("Desktop build dependency contracts passed.");
