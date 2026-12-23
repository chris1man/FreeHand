"""Desktop recovery and packaging contracts; no update server or user credentials."""
from pathlib import Path
import json
import shutil
import subprocess

import pytest

ROOT = Path(__file__).resolve().parents[1]


def test_desktop_source_ui_and_cli_selection():
    node = shutil.which("node")
    if not node:
        pytest.skip("Node is not installed")
    result = subprocess.run([node, str(Path(__file__).with_name("desktop_development.js"))], capture_output=True,
                            text=True, timeout=15)
    assert result.returncode == 0, result.stdout + result.stderr
    assert result.stdout == "ok\n"


@pytest.mark.parametrize("script", ["desktop_recovery.js", "desktop_service.js"])
def test_desktop_service_recovery(script):
    node = shutil.which("node")
    if not node:
        pytest.skip("Node is not installed")
    result = subprocess.run([node, str(Path(__file__).with_name(script))], capture_output=True,
      text=True, timeout=15)
    assert result.returncode == 0, result.stderr


def test_packaging_includes_cli_and_signed_release_configuration():
    data = json.loads((ROOT / "desktop" / "package.json").read_text())
    assert data["build"]["extraResources"][0]["to"] == "freehand"
    # released under Microsoft's name: installed copies update in place only while this stays the same
    assert data["build"]["appId"] == "com.microsoft.freehand"
    assert data["build"]["mac"]["notarize"] and data["build"]["mac"]["hardenedRuntime"]
    assert data["build"]["mac"].get("identity") != "-"
    assert data["dependencies"]["electron-updater"]
    assert "bundle:cli" in data["scripts"]["dist"]
    source = (ROOT / "desktop" / "main.js").read_text(encoding="utf-8")
    assert source.index('"freehand", cli)') < source.index('const dirs =')
    updates = (ROOT / "desktop" / "updates.js").read_text()
    assert "updates.js" in data["build"]["files"]
    assert 'autoUpdater.autoDownload = false' in updates
    assert 'autoUpdater.autoInstallOnAppQuit = false' in updates
    assert 'event.sender === win?.webContents' in source
    assert 'if (DEVELOPMENT) return' in source
    assert 'extraMetadata.freehandDevelopment=true' in (ROOT / "desktop/scripts/dev-app.js").read_text()


def test_the_window_appears_with_its_first_frame_not_as_an_empty_window_before_it():
    main = (ROOT / "desktop/main.js").read_text(encoding="utf-8")
    assert "show: false" in main and 'win.once("ready-to-show", reveal)' in main
    assert 'once("did-fail-load", reveal)' in main               # a page that failed still gets its window
    assert "nativeTheme?.shouldUseDarkColors" in main            # and its colour until then is the system's


def test_windows_moves_its_menu_into_the_page_instead_of_the_native_chrome():
    main = (ROOT / "desktop/main.js").read_text(encoding="utf-8")
    page = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    preload = (ROOT / "desktop/preload.js").read_text(encoding="utf-8")
    assert 'Menu.setApplicationMenu(null)' in main
    assert 'process.platform !== "darwin") win.webContents.on("before-input-event"' in main
    assert 'ipcMain.on("app-command"' in main and 'ipcMain.handle("get-shortcuts"' in main
    assert 'appCommand: (name)' in preload and 'shortcuts: ()' in preload
    assert 'desktop.platform !== "darwin"' in page and 'id = "app-menu"' in page
    assert 'popMenu(appMenu' in page and 'desktop.appCommand("quit")' in page


def test_windows_draws_its_own_title_bar_inside_the_page():
    main = (ROOT / "desktop/main.js").read_text(encoding="utf-8")
    page = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    preload = (ROOT / "desktop/preload.js").read_text(encoding="utf-8")
    css = (ROOT / "src/freehand/web/app.css").read_text(encoding="utf-8")
    assert 'frame: false' in main and 'ipcMain.on("window-control"' in main
    assert 'window-maximized' in main
    assert 'windowAction: (name)' in preload and 'onMaximized: (listener)' in preload
    assert 'control("win-min", "winMin"' in page and 'control("win-max", "winMax"' in page
    assert 'control("win-close", "close"' in page
    assert 'desktop.windowAction("maximize")' in page
    assert 'desktop.other :is(.brand, #head, #drawer > header) { -webkit-app-region: drag; }' in css


def test_russian_is_a_full_optional_ui_language():
    i18n = (ROOT / "src/freehand/web/i18n.js").read_text(encoding="utf-8")
    workbench = (ROOT / "src/freehand/web/workbench.js").read_text(encoding="utf-8")
    assert "const ru = {" in i18n and "const ruPatterns = [" in i18n
    assert 'language === "ru" ? ru : zh' in i18n
    assert 'value === "ru" ? "ru" : "en"' in i18n
    assert '["ru", "Русский"]' in workbench
    assert 'prefs.language === "ru" ? "ru" : "en"' in workbench
    assert 'window.freehandTranslate = translate;' in i18n
    assert 'window.freehandTranslate?.(en) || en' in workbench
    suggestions = (ROOT / "src/freehand/web/suggestions.js").read_text(encoding="utf-8")
    assert 'window.freehandTranslate?.("Ask anything, or describe a task")' in suggestions
    app = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    assert 'window.freehandTranslate?.("New conversation")' in app


def test_local_style_has_no_splash_and_a_plain_f_icon():
    page = (ROOT / "src/freehand/web/index.html").read_text(encoding="utf-8")
    app = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    icon = (ROOT / "src/freehand/web/favicon.svg").read_text(encoding="utf-8")
    css = (ROOT / "src/freehand/web/app.css").read_text(encoding="utf-8")
    assert "splash.js" not in page and "welcome-motion.js" not in page and "pen.js" not in page
    assert "freehandWelcomeMotion" not in app and "logo-on-" not in app
    assert "#0B0B0C" in icon and ">F</text>" in icon
    assert '@import url("/fonts.css")' in css


def test_projects_have_a_panel_and_a_colour_dot():
    app = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    workbench = (ROOT / "src/freehand/web/workbench.js").read_text(encoding="utf-8")
    server = (ROOT / "src/freehand/workbench.py").read_text(encoding="utf-8")
    assert "projectDot" in app and "project-switch" in app
    assert "Project details" in app and "openProject" in app
    assert 'action == "project"' in server and "async project(body)" in workbench


def test_settings_lists_and_controls_follow_the_theme_and_line_up():
    css = (ROOT / "src/freehand/web/app.css").read_text(encoding="utf-8")
    workbench_css = (ROOT / "src/freehand/web/workbench.css").read_text(encoding="utf-8")
    # the native option list inherits light text, so its surface must be dark in the dark theme too
    assert "select option, select optgroup { background-color: var(--raised); color: var(--ink); }" in css
    # the model filter is a search field like the add box beside it: same height, surface and no top margin
    assert ('dialog.settings :is(input[type="text"], input[type="number"], input[type="password"], input[type="url"],\n'
            '  input[type="search"]) {\n'
            '  width: 280px; max-width: 100%; height: var(--set-h); margin: 0; padding: 0 12px; flex: none;') in css
    assert "align-items: center; justify-content: flex-end;" in workbench_css
    # the project's colour dot keeps its size: only the name beside it takes the free space
    assert ".project-switch > span:not(.proj-dot)" in css
    assert ".project-switch > span {" not in css


def test_palettes_are_a_setting_the_page_applies_with_a_light_and_a_dark_form():
    server = (ROOT / "src/freehand/server.py").read_text(encoding="utf-8")
    app = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    workbench = (ROOT / "src/freehand/web/workbench.js").read_text(encoding="utf-8")
    css = (ROOT / "src/freehand/web/app.css").read_text(encoding="utf-8")
    # the server accepts only the named palettes and says which one is in use
    assert '"web_palette": (None, "default", "claude", "graphite", "sage", "dusk", "sand")' in server
    assert '"palette": settings.get("web_palette") or "default"' in server
    # the page applies the one it was given, at load and when chosen
    assert "applyPalette(data.palette)" in app
    assert 'dataset.palette = palette' in app
    assert 'key: "web_palette"' in workbench and '"Claude"' in workbench
    # Claude has its own light and dark forms, and the dark one follows the theme
    assert ':root[data-palette="claude"] {' in css
    assert 'data-palette="claude"][data-theme="dark"]' in css
    light = css.split(':root[data-palette="claude"] {', 1)[1].split("}", 1)[0]
    dark = css.split(':root[data-theme="dark"][data-palette="claude"] {', 1)[1].split("}", 1)[0]
    media_dark = css.split(':root:not([data-theme="light"])[data-palette="claude"] {', 1)[1].split("}", 1)[0]
    assert media_dark.split() == dark.split()
    # the whole palette is Claude's own, not Freehand's base colours showing through
    for token in ("--bg: #faf9f5;", "--side: #f0eee6;", "--raised: #ffffff;", "--ink: #141413;",
                  "--soft: #3d3d3a;", "--muted: #73726c;", "--faint: #9c9a92;", "--hair: #e8e6dc;",
                  "--fill: #f0eee6;", "--accent: #c6613f;", "--select: rgba(198, 97, 63, .22);",
                  "--red: #a42528;", "--ok: #006c10;", "--amber: #895902;", "--codebg: #ffffff;",
                  "--syntax-keyword: #8100c2;", "--syntax-string: #008000;", "--syntax-number: #007f80;",
                  "--syntax-function: #0051c2;", "--syntax-type: #b24a00;", "--add: #cee7d0;",
                  "--del: #f1ced5;", "--link: #1757ac;"):
        assert token in light, token
    for token in ("--bg: #262624;", "--side: #1f1e1d;", "--raised: #30302e;", "--ink: #faf9f5;",
                  "--soft: #d1cfc5;", "--muted: #9c9a92;", "--faint: #73726c;", "--hair: #3d3d3a;",
                  "--accent: #d97757;", "--select: rgba(217, 119, 87, .28);", "--red: #f49090;",
                  "--ok: #53c556;", "--amber: #e49c06;", "--codebg: #1a1918;",
                  "--syntax-keyword: #cc7bf4;", "--syntax-string: #9be963;", "--syntax-number: #5eeded;",
                  "--syntax-function: #70b8ff;", "--syntax-type: #fbad60;", "--add: #28492c;",
                  "--del: #51272e;", "--link: #6aabf1;"):
        assert token in dark, token

def test_the_sidebar_has_a_webgl_ring_with_a_css_fallback():
    page = (ROOT / "src/freehand/web/index.html").read_text(encoding="utf-8")
    app = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    css = (ROOT / "src/freehand/web/app.css").read_text(encoding="utf-8")
    assert '<div class="side-field" aria-hidden="true"><canvas hidden></canvas></div>' in page
    assert "#side {" in css and "isolation: isolate" in css
    assert ".side-field { position: absolute; inset: 0; z-index: -1;" in css
    assert ".side-field:has(canvas[hidden])::before" in css
    assert "@media (forced-colors: active) { .side-field { display: none; } }" in css
    assert "SIDE_RING_VERTEX" in app and "SIDE_RING_FRAGMENT" in app and "getContext(\"webgl\"" in app
    assert "webglcontextlost" in app and "webglcontextrestored" in app
    assert "prefers-reduced-motion: reduce" in app
    assert 'getPropertyValue("--accent")' in app and 'getPropertyValue("--ink")' in app
