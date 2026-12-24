// Build runners never publish: only this joined, verified installer set can become a release draft. Release
// discovery and installation are separate: the app checks GitHub releases and opens the official installer for
// this computer (src-tauri/src/updates.rs); nothing installs in place.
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

// What the package job uploads per platform: the installers Tauri's bundlers write, matched by shape rather than
// by exact name because each bundler spells its own.
function installers(directory) {
  const names = fs.readdirSync(directory).filter((name) => fs.lstatSync(path.join(directory, name)).isFile());
  const pick = (pattern) => names.filter((name) => pattern.test(name)).sort();
  const dmg = pick(/\.dmg$/);
  const deb = pick(/\.deb$/), rpm = pick(/\.rpm$/), appimage = pick(/\.AppImage$/);
  const problems = [];
  if (dmg.length !== 2 || !dmg.some((name) => /aarch64|arm64/.test(name))
    || !dmg.some((name) => /x64|x86_64/.test(name))) problems.push("expected one arm64 and one x64 disk image");
  if (deb.length !== 1 || !deb[0].endsWith("_amd64.deb")) problems.push("expected one amd64 deb package");
  if (rpm.length !== 1 || !rpm[0].endsWith(".x86_64.rpm")) problems.push("expected one x86_64 rpm package");
  if (appimage.length !== 1 || !appimage[0].endsWith("_amd64.AppImage")) problems.push("expected one amd64 AppImage");
  const found = [...dmg, ...deb, ...rpm, ...appimage];
  const extra = names.filter((name) => !found.includes(name) && !/\.(sig|sha256)$/.test(name));
  if (extra.length) problems.push(`unexpected files: ${extra.join(", ")}`);
  if (problems.length) throw new Error(problems.join("; "));
  return [...found].sort();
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
  const files = installers(directory).map((name) => path.join(directory, name));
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
    } else if (command === "publish") {
      const [directory, channel, signed, commit] = args;
      if (!["true", "false"].includes(signed)) throw new Error("Specify whether macOS builds are signed");
      publish(directory, { version, channel, macSigned: signed === "true", commit });
    } else throw new Error("Expected settings or publish");
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}

module.exports = { settings, installers, publish };
