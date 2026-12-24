// Build runners never publish: only this staged, renamed and verified installer set can become a release draft.
// Release discovery and installation are separate: the app checks GitHub releases and opens the official
// installer for this computer (src-tauri/src/updates.rs), whose expected asset names must match `expected`.
const fs = require("node:fs");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
const REPO = "microsoft/FreeHand";
const SEMVER = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/;
const STABLE = /^\d+\.\d+\.\d+$/;

function settings(version, channel, macSigned) {
  if (!SEMVER.test(version) || !["preview", "stable"].includes(channel) || typeof macSigned !== "boolean") {
    throw new Error("Invalid release settings");
  }
  if (channel === "stable" && (!macSigned || !STABLE.test(version))) {
    throw new Error("Stable releases require signed macOS builds and a stable version");
  }
}

// The asset names a release publishes and the app looks for. The bundlers name their files after the product,
// binary and architecture (`Freehand_0.2.0_aarch64.dmg`, `freehand-desktop_0.2.0_amd64.deb`,
// `Freehand_0.2.0_x64-setup.exe`, ...), so `stage` renames them to these names before anything is uploaded.
function expected(version) {
  return {
    mac: [`Freehand-${version}-arm64.dmg`, `Freehand-${version}.dmg`],
    linux: [`Freehand-${version}.AppImage`, `freehand-desktop_${version}_amd64.deb`,
      `freehand-desktop-${version}.x86_64.rpm`],
    windows: [`Freehand-Setup-${version}.exe`],
  };
}

// The published name for one installer a bundler produced, or null for anything that is not an installer.
// macOS needs the architecture in the bundler's file name; the other names do not depend on how it is spelled.
function published(version, name) {
  const lower = name.toLowerCase();
  const names = expected(version);
  if (lower.endsWith(".dmg")) {
    if (/aarch64|arm64/.test(lower)) return names.mac[0];
    if (/x64|x86_64/.test(lower)) return names.mac[1];
    return null;
  }
  if (lower.endsWith(".appimage")) return names.linux[0];
  if (lower.endsWith(".deb")) return names.linux[1];
  if (lower.endsWith(".rpm")) return names.linux[2];
  if (/setup[^\\/]*\.exe$/.test(lower)) return names.windows[0];
  return null;
}

function walk(directory) {
  const found = [];
  for (const entry of fs.readdirSync(directory, { withFileTypes: true })) {
    const full = path.join(directory, entry.name);
    if (entry.isDirectory()) found.push(...walk(full));
    else if (entry.isFile()) found.push(full);
  }
  return found;
}

// Copies the installers the package runners uploaded into a fresh directory under their published names and
// checks that every platform and architecture of the release matrix is there exactly once. Other files the
// runners left (MSI, signatures, checksums) are ignored. A Windows installer is optional: the matrix has none.
function stage(source, output, version) {
  if (fs.existsSync(output)) throw new Error("Output directory must not already exist");
  const names = expected(version);
  const picked = new Map();
  for (const file of walk(source)) {
    const target = published(version, path.basename(file));
    if (!target) continue;
    if (picked.has(target)) {
      throw new Error(`Duplicate installer for ${target}: ${path.relative(source, file)}`);
    }
    picked.set(target, file);
  }
  const missing = [...names.mac, ...names.linux].filter((name) => !picked.has(name));
  if (missing.length) throw new Error(`Missing installers: ${missing.join(", ")}`);
  fs.mkdirSync(output, { recursive: true });
  for (const [target, file] of picked) fs.copyFileSync(file, path.join(output, target));
  return fs.readdirSync(output).sort();
}

function publish(directory, { version, channel, macSigned, commit }, run = execFileSync) {
  settings(version, channel, macSigned);
  if (!/^[a-f0-9]{40}$/.test(commit)) throw new Error("A full release commit is required");
  const gh = (args) => run("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  const tag = `v${version}`;
  const releases = JSON.parse(gh(["api", "--paginate", "--slurp", `repos/${REPO}/releases?per_page=100`])).flat();
  // Refuse even a partially uploaded draft. A maintainer can remove that draft explicitly before retrying.
  if (releases.some((release) => release.tag_name === tag)) {
    throw new Error("Release already exists; nothing overwritten");
  }
  const refs = JSON.parse(gh(["api", `repos/${REPO}/git/matching-refs/tags/${tag}`]));
  const ref = refs.find((value) => value.ref === `refs/tags/${tag}`);
  if (ref) {
    let object = ref.object;
    for (let depth = 0; object.type === "tag" && depth < 5; depth++) {
      if (!/^[a-f0-9]{40}$/.test(object.sha)) throw new Error("Invalid tag object");
      object = JSON.parse(gh(["api", `repos/${REPO}/git/tags/${object.sha}`])).object;
    }
    if (object.type !== "commit" || object.sha !== commit) throw new Error("Existing tag points to another commit");
  }
  const names = expected(version);
  const allowed = [...names.mac, ...names.linux, ...names.windows].sort();
  const present = fs.readdirSync(directory).filter((name) => fs.lstatSync(path.join(directory, name)).isFile()).sort();
  const unexpected = present.filter((name) => !allowed.includes(name));
  const missing = [...names.mac, ...names.linux].filter((name) => !present.includes(name));
  if (unexpected.length || missing.length) {
    throw new Error("Release directory must hold exactly the staged installers"
      + ` (unexpected: ${unexpected.join(", ") || "none"}; missing: ${missing.join(", ") || "none"})`);
  }
  const files = present.map((name) => path.join(directory, name));
  const notes = [`Desktop ${channel} build. Verify installation and upgrades on each target before publishing.`,
    "Installers are replaced by hand: download the one for this computer and install it over the old version."];
  if (!macSigned) {
    notes.push("macOS previews are ad-hoc signed, not notarized. Install manually; no in-place Mac updates.");
  }
  gh(["release", "create", tag, ...files, "--repo", REPO, "--draft", "--target", commit,
    "--title", `Freehand ${version}`, "--notes", notes.join("\n\n"),
    ...(channel === "preview" ? ["--prerelease"] : [])]);
}

if (require.main === module) {
  const [command, ...args] = process.argv.slice(2);
  const version = require("../package.json").version;
  try {
    if (command === "settings") {
      const [channel, signed] = args;
      if (!["true", "false"].includes(signed)) throw new Error("Specify whether macOS builds are signed");
      settings(version, channel, signed === "true");
    } else if (command === "stage") {
      const [source, output] = args;
      for (const name of stage(source, output, version)) console.log(`Staged ${name}`);
    } else if (command === "publish") {
      const [directory, channel, signed, commit] = args;
      if (!["true", "false"].includes(signed)) throw new Error("Specify whether macOS builds are signed");
      publish(directory, { version, channel, macSigned: signed === "true", commit });
    } else throw new Error("Expected settings, stage or publish");
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = { settings, expected, published, stage, publish };
