const assert = require("node:assert/strict");
const { test } = require("node:test");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { settings, expected, published, stage, publish } = require("../desktop/scripts/release-desktop");
const version = "0.2.0";
const commit = "a".repeat(40);
// What the Tauri bundlers leave in the uploaded artifacts: product/binary names, underscores, `-setup`.
const BUNDLES = ["Freehand_0.2.0_aarch64.dmg", "Freehand_0.2.0_x64.dmg",
  "freehand-desktop_0.2.0_amd64.AppImage", "freehand-desktop_0.2.0_amd64.deb",
  "freehand-desktop-0.2.0-1.x86_64.rpm"];

function temp(t, prefix) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  return root;
}

function artifacts(t, names = BUNDLES) {
  const root = temp(t, "freehand-artifacts-");
  for (const name of names) fs.writeFileSync(path.join(root, name), `installer ${name}`);
  return root;
}

function staged(t, extra = []) {
  const output = path.join(temp(t, "freehand-release-"), "staged");
  stage(artifacts(t, [...BUNDLES, ...extra]), output, version);
  return output;
}

const publishedNames = (v = version) => {
  const names = expected(v);
  return [...names.mac, ...names.linux].sort();
};

function gh({ releases = [], refs = [], tagCommit = commit } = {}) {
  const calls = [];
  const run = (command, args) => {
    assert.equal(command, "gh");
    calls.push(args);
    const endpoint = args.find((arg) => arg.startsWith("repos/")) || "";
    if (endpoint.includes("/releases")) return JSON.stringify(releases);
    if (endpoint.includes("/matching-refs/")) return JSON.stringify(refs);
    if (endpoint.includes("/git/tags/")) return JSON.stringify({ object: { type: "commit", sha: tagCommit } });
    return "";
  };
  return { calls, run };
}

test("settings accept preview and signed stable releases only", () => {
  settings("0.2.0", "preview", false);
  settings("0.2.0-beta.1", "preview", false);
  settings("0.2.0", "stable", true);
  for (const [v, channel, signed] of [["0.2", "preview", false], ["0.2.0", "nightly", false],
    ["0.2.0", "stable", false], ["0.2.0-beta.1", "stable", true], ["0.2.0", "preview", "true"]]) {
    assert.throws(() => settings(v, channel, signed), /Invalid release settings|Stable releases/);
  }
});

test("the published names are the ones the app looks for in a release", () => {
  const rust = fs.readFileSync(path.join(__dirname, "../desktop/src-tauri/src/updates.rs"), "utf8")
    .replace(/\r\n/g, "\n");
  const table = rust.split("pub fn installer_names")[1].split("\n}\n")[0];
  const looked = [...table.matchAll(/format!\("([^"]*\{version\}[^"]*)"\)/g)]
    .map((match) => match[1].replace("{version}", version));
  assert.deepEqual(new Set(looked), new Set([...publishedNames(), ...expected(version).windows]));
  assert.deepEqual(publishedNames(), ["Freehand-0.2.0-arm64.dmg", "Freehand-0.2.0.AppImage", "Freehand-0.2.0.dmg",
    "freehand-desktop-0.2.0.x86_64.rpm", "freehand-desktop_0.2.0_amd64.deb"]);
  assert.deepEqual(expected(version).windows, ["Freehand-Setup-0.2.0.exe"]);
});

test("bundler file names are mapped to the published names by platform and architecture", () => {
  const names = expected(version);
  assert.equal(published(version, "Freehand_0.2.0_aarch64.dmg"), names.mac[0]);
  assert.equal(published(version, "Freehand_0.2.0_x64.dmg"), names.mac[1]);
  assert.equal(published(version, "Freehand_0.2.0_arm64.dmg"), names.mac[0]);
  assert.equal(published(version, "Freehand_0.2.0_x86_64.dmg"), names.mac[1]);
  assert.equal(published(version, "Freehand_0.2.0.dmg"), null, "a disk image must say which architecture it is");
  assert.equal(published(version, "freehand-desktop_0.2.0_amd64.deb"), names.linux[1]);
  assert.equal(published(version, "freehand_0.2.0_amd64.deb"), names.linux[1]);
  assert.equal(published(version, "freehand-desktop-0.2.0-1.x86_64.rpm"), names.linux[2]);
  assert.equal(published(version, "freehand-desktop_0.2.0_amd64.AppImage"), names.linux[0]);
  assert.equal(published(version, "Freehand_0.2.0_x64-setup.exe"), names.windows[0]);
  assert.equal(published(version, "Freehand-Beta-Setup-0.2.0.exe"), names.windows[0]);
  for (const other of ["Freehand_0.2.0_x64_en-US.msi", "Freehand.app", "notes.txt", "Freehand_0.2.0_x64.dmg.sig"]) {
    assert.equal(published(version, other), null, other);
  }
});

test("staging renames every installer, ignores other files and refuses missing or duplicate ones", (t) => {
  const source = artifacts(t);
  fs.writeFileSync(path.join(source, "Freehand_0.2.0_x64_en-US.msi"), "not published");
  fs.mkdirSync(path.join(source, "Freehand.app"));
  const nested = path.join(source, "nested");
  fs.mkdirSync(nested);
  fs.writeFileSync(path.join(nested, "Freehand_0.2.0_x64-setup.exe"), "installer setup");
  const output = path.join(temp(t, "freehand-release-"), "staged");
  assert.deepEqual(stage(source, output, version), [...publishedNames(), "Freehand-Setup-0.2.0.exe"].sort());
  assert.equal(fs.readFileSync(path.join(output, "Freehand-0.2.0-arm64.dmg"), "utf8"),
    "installer Freehand_0.2.0_aarch64.dmg");
  assert.equal(fs.readFileSync(path.join(output, "Freehand-Setup-0.2.0.exe"), "utf8"), "installer setup");
  assert.throws(() => stage(source, output, version), /must not already exist/);
  const missing = artifacts(t, BUNDLES.filter((name) => !name.includes("aarch64")));
  assert.throws(() => stage(missing, path.join(temp(t, "freehand-release-"), "out"), version),
    /Missing installers: Freehand-0.2.0-arm64.dmg/);
  const duplicate = artifacts(t, [...BUNDLES, "freehand_0.2.0_amd64.deb"]);
  assert.throws(() => stage(duplicate, path.join(temp(t, "freehand-release-"), "out"), version),
    /Duplicate installer for freehand-desktop_0.2.0_amd64.deb/);
});

test("publishing drafts one release with the staged installers and refuses to overwrite", (t) => {
  const dir = staged(t);
  const preview = gh();
  publish(dir, { version, channel: "preview", macSigned: false, commit }, preview.run);
  const create = preview.calls.at(-1);
  assert.equal(create[0], "release");
  assert.equal(create[1], "create");
  assert.equal(create[2], "v0.2.0");
  for (const name of publishedNames()) assert.ok(create.includes(path.join(dir, name)), name);
  assert.ok(create.includes("--draft") && create.includes("--prerelease") && create.includes(commit));
  assert.match(create[create.indexOf("--notes") + 1], /installed|not notarized/);
  const windows = staged(t, ["Freehand_0.2.0_x64-setup.exe"]);
  const withWindows = gh();
  publish(windows, { version, channel: "stable", macSigned: true, commit }, withWindows.run);
  const stable = withWindows.calls.at(-1);
  assert.ok(!stable.includes("--prerelease"));
  assert.ok(stable.includes(path.join(windows, "Freehand-Setup-0.2.0.exe")));
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit },
    gh({ releases: [{ tag_name: "v0.2.0", draft: true }] }).run), /already exists/);
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit: "short" }, gh().run),
    /full release commit/);
});

test("publishing refuses a directory that is not exactly the staged set", (t) => {
  const dir = staged(t);
  fs.rmSync(path.join(dir, "Freehand-0.2.0.AppImage"));
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit }, gh().run),
    /missing: Freehand-0.2.0.AppImage/);
  const extra = staged(t);
  fs.writeFileSync(path.join(extra, "Freehand_0.2.0_x64-setup.exe"), "unnamed");
  assert.throws(() => publish(extra, { version, channel: "preview", macSigned: false, commit }, gh().run),
    /unexpected: Freehand_0\.2\.0_x64-setup\.exe/);
});

test("an existing tag must point at the release commit", (t) => {
  const dir = staged(t);
  const annotated = gh({
    refs: [{ ref: "refs/tags/v0.2.0", object: { type: "tag", sha: "b".repeat(40) } }], tagCommit: commit,
  });
  publish(dir, { version, channel: "preview", macSigned: false, commit }, annotated.run);
  assert.ok(annotated.calls.some((args) => args.some((arg) => arg.includes("/git/tags/"))));
  const elsewhere = gh({ refs: [{ ref: "refs/tags/v0.2.0", object: { type: "commit", sha: "c".repeat(40) } }] });
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit }, elsewhere.run),
    /another commit/);
});
