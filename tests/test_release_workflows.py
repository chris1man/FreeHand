"""Publishing must validate the release ref, not rely on an unrelated green main build."""
from pathlib import Path
import json
import re

import pytest

from freehand import __version__

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS = ROOT / ".github" / "workflows"


def test_desktop_package_and_lockfile_versions_match_the_cli():
    package = json.loads((ROOT / "desktop" / "package.json").read_text())
    lock = json.loads((ROOT / "desktop" / "package-lock.json").read_text())
    assert package["version"] == __version__
    assert lock["version"] == __version__
    assert lock["packages"][""]["version"] == __version__


def job(source, name):
    match = re.search(rf"(?ms)^  {re.escape(name)}:\n(.*?)(?=^  [\w-]+:\n|\Z)", source)
    assert match, f"Missing workflow job: {name}"
    return match.group(1)


@pytest.mark.parametrize("workflow,publisher", [("release.yml", "pypi"), ("desktop-release.yml", "package")])
def test_publishers_require_the_shared_checks_on_the_release_ref(workflow, publisher):
    source = (WORKFLOWS / workflow).read_text()
    checks = job(source, "checks")
    assert checks.strip() == "uses: ./.github/workflows/ci.yml"
    publishing = job(source, publisher)
    assert "    needs: checks\n" in publishing
    assert not re.search(r"^    (if|continue-on-error):", publishing, re.MULTILINE)
    assert "ref:" not in source


def test_shared_checks_cover_supported_platforms_browser_runtime_install_and_dependencies():
    source = (WORKFLOWS / "ci.yml").read_text()
    assert "  workflow_call:\n" in source
    tests = job(source, "core")
    assert "os: [ubuntu-latest, macos-latest, windows-latest]" in tests
    assert 'python: ["3.10", "3.14"]' in tests
    assert "pytest -q --suite=core" in tests
    quality = job(source, "quality")
    for command in ("pyflakes src tests .github/scripts", "node --check", "uv build", "actionlint"):
        assert command in quality
    assert "desktop/scripts/*.js desktop/ui/*.js" in quality
    browser = job(source, "browser")
    assert "--suite=browser --require-browser" in browser
    assert "{os: ubuntu-latest, shard: 1, total: 3}" in browser
    assert "{os: macos-latest, shard: 1, total: 4}" in browser
    assert "{os: windows-latest, shard: 1, total: 1}" in browser
    assert "--shard=${{ matrix.shard }}/${{ matrix.total }}" in browser
    assert "--python 3.9" in job(source, "runtime-python39")
    assert 'sh install.sh' in job(source, "install-script")
    dependencies = job(source, "desktop-dependencies")
    commands = ("npm ci", "python3 ../.github/scripts/npm_audit.py", "npm run test:build-deps",
                "npm run test:release", "cargo test --locked --manifest-path src-tauri/Cargo.toml")
    positions = [dependencies.index(command) for command in commands]
    assert positions == sorted(positions)
    assert "libwebkit2gtk-4.1-dev" in dependencies and "rustup toolchain install stable" in dependencies
    assert "--omit" not in dependencies
    assert "continue-on-error" not in source


def test_desktop_lockfile_holds_only_the_tauri_cli_and_its_platform_binaries():
    lock = json.loads((ROOT / "desktop" / "package-lock.json").read_text())
    names = {path.rsplit("node_modules/", 1)[-1] for path in lock["packages"] if path}
    assert names and all(name == "@tauri-apps/cli" or name.startswith("@tauri-apps/cli-") for name in names), names
    for gone in ("electron", "electron-builder", "electron-updater", "minimatch", "cross-spawn"):
        assert gone not in names, gone


def test_desktop_build_node_requirement_matches_the_toolchain_and_docs():
    package = json.loads((ROOT / "desktop" / "package.json").read_text())
    assert package["engines"]["node"] == ">=22.12.0"
    for workflow in ("ci.yml", "desktop-release.yml"):
        source = (WORKFLOWS / workflow).read_text()
        assert re.search(r"node-version: [\"']22[\"']", source)
        assert not re.search(r"node-version: [\"']20[\"']", source)
    for name in ("README.md", "README.zh-CN.md", "desktop/README.md"):
        source = (ROOT / name).read_text(encoding="utf-8")
        assert "Node 22.12" in source
        assert "coming soon" not in source and "Linux" in source and "Windows" in source and "x64" in source


def test_workflows_declare_least_privilege_permissions_and_pin_third_party_actions():
    sha_ref = re.compile(r"uses:\s+[\w.-]+/[\w.-]+@[0-9a-f]{40}\b")
    for path in sorted(WORKFLOWS.glob("*.yml")):
        source = path.read_text()
        assert re.search(r"(?m)^permissions:\n  contents: read\n", source), path.name
        for line in source.splitlines():
            stripped = line.strip()
            if stripped.startswith("- uses:") or stripped.startswith("uses:"):
                if "./.github/" in stripped:
                    continue
                assert sha_ref.search(stripped), (path.name, stripped)
    desktop_release = (WORKFLOWS / "desktop-release.yml").read_text()
    assert "APPLE_API_KEY_PATH" not in desktop_release
    assert re.search(r"(?ms)allow_unsigned:.*?default:\s*false\b", desktop_release)
    assert "if: runner.os == 'macOS' && !inputs.allow_unsigned" in desktop_release


def test_signing_secrets_reach_only_the_macos_build_and_publish_drops_checkout_credentials():
    source = (WORKFLOWS / "desktop-release.yml").read_text()
    package = job(source, "package")
    job_env = re.search(r"(?ms)^    env:\n(.*?)^    steps:", package).group(1)
    assert "secrets." not in job_env                            # not to uv sync, npm ci or the tests
    build = re.search(r"(?ms)^      - name: Build self-contained CLI and installers\n(.*?)(?=^      - )", package)
    assert build
    for secret, variable in (("MAC_CSC_LINK", "APPLE_CERTIFICATE"),
                             ("MAC_CSC_KEY_PASSWORD", "APPLE_CERTIFICATE_PASSWORD"),
                             ("APPLE_API_ISSUER", "APPLE_API_ISSUER")):
        assert f"{variable}: ${{{{ runner.os == 'macOS' && secrets.{secret} || '' }}}}" in build.group(1)
    required = re.search(r"(?ms)^      - name: Require macOS signing credentials\n(.*?)(?=^      - )", package)
    assert required
    for secret in ("MAC_CSC_LINK", "MAC_CSC_KEY_PASSWORD", "APPLE_API_KEY_ID", "APPLE_API_ISSUER"):
        assert f"secrets.{secret}" in required.group(1)
    assert package.index("npm ci") < package.index("secrets.MAC_CSC_LINK")
    publish = job(source, "publish")
    checkout = publish.split("- uses: actions/checkout", 1)[1].split("- ", 1)[0]
    assert "persist-credentials: false" in checkout
    assert "npm ci --ignore-scripts" in publish


def test_only_the_local_service_page_may_reach_the_shell_commands():
    folder = ROOT / "desktop" / "src-tauri" / "capabilities"
    main = json.loads((folder / "main.json").read_text())
    assert main["windows"] == ["main"] and main["remote"] == {"urls": ["http://127.0.0.1:*"]}
    for name in ("notice", "recovery"):
        assert "remote" not in json.loads((folder / f"{name}.json").read_text())
    bridge = (ROOT / "desktop" / "src-tauri" / "src" / "bridge.rs").read_text(encoding="utf-8")
    window = (ROOT / "desktop" / "src-tauri" / "src" / "window.rs").read_text(encoding="utf-8")
    assert 'on_navigation(move |target|' in window and "service::origin_of(target.as_str()) == origin" in window
    # the notice and recovery commands only answer their own window
    for command in ("notice_resize", "notice_open", "notice_pointer", "recovery_choice"):
        body = bridge.split(f"pub fn {command}(", 1)[1].split("\n}\n", 1)[0]
        assert 'window.label() !=' in body, command
    build = (ROOT / "desktop" / "src-tauri" / "build.rs").read_text(encoding="utf-8")
    assert "AppManifest::new().commands(COMMANDS)" in build


def test_one_required_result_checks_skips_and_failures_without_skipping_the_workflow():
    source = (WORKFLOWS / "ci.yml").read_text()
    assert "paths-ignore:" not in source and "paths:" not in source.split("jobs:")[0]
    assert "cancel-in-progress:" in source and "github.event_name == 'pull_request'" in source
    assert "group: ci-${{ github.workflow }}-" in source
    result = job(source, "result")
    assert "name: CI result" in result and "if: always()" in result
    checks = re.findall(r"^  ([\w-]+):$", source.split("jobs:", 1)[1], re.MULTILINE)
    needs = re.search(r"needs: \[([^]]+)\]", result).group(1).split(", ")
    assert set(needs) == set(checks) - {"result"}
    assert "toJSON(needs)" in result and "ci.py result" in result
    for name in set(needs) - {"scope", "quality"}:
        source_job = job(source, name)
        assert "needs: [scope, quality]" in source_job
        assert "if: needs.scope.outputs.full == 'true'" in source_job
    for name in ("core", "browser"):
        source_job = job(source, name)
        assert "--durations=20" in source_job and "--junitxml=" in source_job
        assert "if: always()" in source_job and "actions/upload-artifact@" in source_job


def test_packaging_uses_validated_sources_and_smoke_tests_the_native_bundle_instead_of_repeating_pytest():
    source = (WORKFLOWS / "desktop-release.yml").read_text()
    package = job(source, "package")
    assert "needs: checks" in package
    assert "pytest" not in package and "pyflakes" not in package
    for command in ("npm_audit.py", "npm run test:build-deps", "npm run test:release", "npm run bundle:cli",
                    "npx tauri build"):
        assert command in package
    # One script for every platform (Windows has no sh), and the bundle is started with a home of its own.
    assert json.loads((ROOT / "desktop" / "package.json").read_text())["scripts"]["bundle:cli"] == (
        "node scripts/bundle-cli.js")
    bundle = (ROOT / "desktop" / "scripts" / "bundle-cli.js").read_text()
    assert '["--version"], { FREEHAND_HOME: home }' in bundle and "mkdtempSync" in bundle


def test_desktop_publishing_joins_all_platforms_and_never_lets_builders_upload():
    source = (WORKFLOWS / "desktop-release.yml").read_text()
    package = job(source, "package")
    assert "contents: write" not in package and "GH_TOKEN" not in package
    assert "release-desktop.js settings" in package
    assert "options: [preview, stable]" in source and "default: preview" in source
    assert "group: desktop-release" in source and "cancel-in-progress: false" in source
    publishing = job(source, "publish")
    assert "needs: [checks, package]" in publishing
    assert "if: inputs.publish" in publishing
    assert "always()" not in publishing and "continue-on-error" not in source
    assert "merge-multiple: true" not in publishing
    assert "release-desktop.js stage" in publishing and "release-desktop.js publish" in publishing
    assert publishing.index("release-desktop.js stage") < publishing.index("release-desktop.js publish")
    assert "RELEASE_COMMIT: ${{ github.sha }}" in publishing


def test_desktop_checks_use_the_persisted_update_channel():
    package_json = json.loads((ROOT / "desktop/package.json").read_text())
    assert package_json["freehandUpdateChannel"] == "preview"
    assert package_json["freehandMacSigned"] is False
    package = (ROOT / "desktop/src-tauri/src/package.rs").read_text(encoding="utf-8")
    assert 'option_env!("FREEHAND_UPDATE_CHANNEL")' in package and 'get("freehandUpdateChannel")' in package
    build = (ROOT / "desktop/src-tauri/build.rs").read_text(encoding="utf-8")
    assert "cargo:rerun-if-env-changed=FREEHAND_UPDATE_CHANNEL" in build
    source = (WORKFLOWS / "desktop-release.yml").read_text()
    assert "FREEHAND_UPDATE_CHANNEL: ${{ inputs.channel }}" in source
    updater = (ROOT / "desktop/src-tauri/src/updates.rs").read_text(encoding="utf-8")
    assert "&crate::package::version()" in updater


def test_linux_desktop_release_builds_and_collects_rpm_alongside_existing_formats():
    package = json.loads((ROOT / "desktop" / "package.json").read_text())
    assert package["homepage"] == "https://github.com/microsoft/FreeHand"
    config = json.loads((ROOT / "desktop" / "src-tauri" / "tauri.conf.json").read_text())
    assert config["bundle"]["targets"] == "all"          # each runner bundles the formats of its own platform
    assert config["bundle"]["publisher"] == "Microsoft Corporation"
    source = (WORKFLOWS / "desktop-release.yml").read_text()
    packaging = job(source, "package")
    # The native runners are x64; the bundled CLI and the shell must have the same architecture.
    assert "os: [macos-15, macos-15-intel, ubuntu-24.04]" in packaging
    linux_deps = re.search(
        r"(?ms)^      - name: Install Linux packaging tools and Tauri dependencies\n(.*?)(?=^      - )", packaging,
    )
    assert linux_deps
    assert "if: runner.os == 'Linux'" in linux_deps.group(1)
    assert "sudo apt-get install -y --no-install-recommends rpm xz-utils" in linux_deps.group(1)
    assert "libwebkit2gtk-4.1-dev" in linux_deps.group(1)
    assert packaging.index("Install Linux packaging tools") < packaging.index("npm run bundle:cli")
    for suffix in ("dmg", "deb", "rpm", "appimage"):
        assert f"            desktop/src-tauri/target/release/bundle/{suffix}/*." in packaging
    assert "npx tauri build" in packaging and "electron-builder" not in source
    assert "release-desktop.js publish" in job(source, "publish")


def test_windows_install_and_browser_are_part_of_the_required_jobs():
    workflow = (WORKFLOWS / 'ci.yml').read_text()
    install = job(workflow, 'install-script')
    assert 'windows-latest' in install and 'install.ps1' in install
    assert 'FREEHAND_INSTALL_SPEC' not in install.split('shell: powershell')[1] and 'UV_TOOL_DIR' in install
    browser = job(workflow, 'browser')
    assert 'windows-latest' in browser
    assert 'test_drive_paths' in browser and 'test_terminal_does_not_send' in browser
    assert 'test_image_actions_copy' in browser and '--require-browser' in browser


def test_local_windows_desktop_builds_are_not_published_by_the_release_workflows():
    workflow = (WORKFLOWS / 'desktop-release.yml').read_text()
    publisher = (ROOT / 'desktop/scripts/release-desktop.js').read_text(encoding='utf-8')
    assert 'windows-' not in workflow and '.exe' not in workflow      # the release matrix has no Windows runner
    assert 'Freehand-Beta-Setup-' not in publisher                     # local build names never reach a release as-is
    assert 'Freehand-Setup-${version}.exe' in publisher                # a Windows installer is optional and renamed
    data = json.loads((ROOT / 'desktop/package.json').read_text())
    assert 'tauri build' in data['scripts']['dist'] and 'name-installer.js' in data['scripts']['dist']
    assert "install.ps1" not in (WORKFLOWS / "release.yml").read_text()


def test_cross_platform_smoke_uses_an_isolated_home():
    manifest = json.loads((ROOT / "desktop/package.json").read_text())
    assert manifest["scripts"]["smoke"] == "node scripts/smoke.js"
    smoke = (ROOT / "desktop/scripts/smoke.js").read_text(encoding="utf-8")
    assert 'FREEHAND_DESKTOP_SMOKE: "1"' in smoke and "freehand-desktop" in smoke
    shell = (ROOT / "desktop/src-tauri/src/lib.rs").read_text(encoding="utf-8")
    assert 'std::env::set_var("FREEHAND_HOME", profile.join("home"))' in shell
    assert 'std::env::set_var("FREEHAND_DESKTOP_USER_DATA", &profile)' in shell
    window = (ROOT / "desktop/src-tauri/src/window.rs").read_text(encoding="utf-8")
    module = window.split("pub mod smoke {", 1)[1]
    assert 'service::call_service(&address, "/api/shutdown"' in module
    assert "app.exit(if passed && stopped { 0 } else { 1 })" in module


def test_every_install_guide_distinguishes_the_windows_preview_from_the_existing_wheel():
    for suffix in ("", ".zh-CN", ".es", ".fr", ".ko", ".ja"):
        readme = (ROOT / f"README{suffix}.md").read_text(encoding="utf-8")
        assert "docs/windows.md" in readme and "install.ps1" in readme, suffix
        assert "0.1.6" in readme and "Git for Windows" in readme, suffix
