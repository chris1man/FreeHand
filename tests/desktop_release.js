const assert = require("node:assert/strict");
const { test } = require("node:test");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { settings, installers, publish } = require("../desktop/scripts/release-desktop");
const version = "0.2.0";
const commit = "a".repeat(40);

function artifactDir(t, names = ["Freehand_0.2.0_aarch64.dmg", "Freehand_0.2.0_x64.dmg",
  "freehand_0.2.0_amd64.deb", "freehand-0.2.0-1.x86_64.rpm", "freehand_0.2.0_amd64.AppImage"]) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "freehand-release-"));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  for (const name of names) fs.writeFileSync(path.join(root, name), `installer ${name}`);
  return root;
}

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

test("the installer set is exactly the Tauri bundles for every platform", (t) => {
  const dir = artifactDir(t);
  assert.deepEqual(installers(dir), ["Freehand_0.2.0_aarch64.dmg", "Freehand_0.2.0_x64.dmg",
    "freehand-0.2.0-1.x86_64.rpm", "freehand_0.2.0_amd64.AppImage", "freehand_0.2.0_amd64.deb"]);
  for (const missing of ["Freehand_0.2.0_x64.dmg", "freehand_0.2.0_amd64.deb", "freehand-0.2.0-1.x86_64.rpm",
    "freehand_0.2.0_amd64.AppImage"]) {
    const partial = artifactDir(t, fs.readdirSync(dir).filter((name) => name !== missing));
    assert.throws(() => installers(partial), /expected/);
  }
  assert.throws(() => installers(artifactDir(t, [...fs.readdirSync(dir), "notes.txt"])), /unexpected files/);
  assert.throws(() => installers(artifactDir(t, ["Freehand_0.2.0_x64.dmg"])), /expected/);
});

test("publishing drafts one release with every installer and refuses to overwrite", (t) => {
  const dir = artifactDir(t);
  const preview = gh();
  publish(dir, { version, channel: "preview", macSigned: false, commit }, preview.run);
  const create = preview.calls.at(-1);
  assert.equal(create[0], "release");
  assert.equal(create[1], "create");
  assert.equal(create[2], "v0.2.0");
  for (const name of installers(dir)) assert.ok(create.includes(path.join(dir, name)), name);
  assert.ok(create.includes("--draft") && create.includes("--prerelease") && create.includes(commit));
  assert.match(create[create.indexOf("--notes") + 1], /installed|not notarized/);
  const stable = gh();
  publish(dir, { version, channel: "stable", macSigned: true, commit }, stable.run);
  assert.ok(!stable.calls.at(-1).includes("--prerelease"));
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit },
    gh({ releases: [{ tag_name: "v0.2.0", draft: true }] }).run), /already exists/);
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit: "short" }, gh().run),
    /full release commit/);
});

test("an existing tag must point at the release commit", (t) => {
  const dir = artifactDir(t);
  const annotated = gh({
    refs: [{ ref: "refs/tags/v0.2.0", object: { type: "tag", sha: "b".repeat(40) } }], tagCommit: commit,
  });
  publish(dir, { version, channel: "preview", macSigned: false, commit }, annotated.run);
  assert.ok(annotated.calls.some((args) => args.some((arg) => arg.includes("/git/tags/"))));
  const elsewhere = gh({ refs: [{ ref: "refs/tags/v0.2.0", object: { type: "commit", sha: "c".repeat(40) } }] });
  assert.throws(() => publish(dir, { version, channel: "preview", macSigned: false, commit }, elsewhere.run),
    /another commit/);
});
