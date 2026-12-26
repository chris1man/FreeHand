"""Desktop shell and packaging contracts for the Tauri app; no update server or user credentials."""
from pathlib import Path
import json

ROOT = Path(__file__).resolve().parents[1]


def desktop_source(name):
    return (ROOT / "desktop" / "src-tauri" / "src" / name).read_text(encoding="utf-8")


def test_packaging_keeps_identity_bundled_cli_and_signed_macos_builds():
    data = json.loads((ROOT / "desktop" / "package.json").read_text())
    config = json.loads((ROOT / "desktop" / "src-tauri" / "tauri.conf.json").read_text())
    assert config["bundle"]["resources"] == {"../runtime/freehand": "freehand"}
    # released under Microsoft's name: the installed app keeps the identifier Electron used
    assert config["identifier"] == "com.microsoft.freehand"
    assert config["bundle"]["macOS"]["hardenedRuntime"] is True
    assert config["bundle"]["windows"]["webviewInstallMode"]["type"] == "downloadBootstrapper"
    assert "electron" not in data.get("dependencies", {}) and "electron" not in data["devDependencies"]
    assert data["devDependencies"] == {"@tauri-apps/cli": data["devDependencies"]["@tauri-apps/cli"]}
    assert "bundle:cli" in data["scripts"]["dist"] and "tauri build" in data["scripts"]["dist"]
    source = desktop_source("service.rs")
    assert 'join("freehand").join(cli)' in source
    assert source.index('join("freehand").join(cli)') < source.index('get("cli")')  # bundled before a remembered CLI
    updates = desktop_source("updates.rs")
    assert "pub fn development() -> bool" in updates and "if development()" in updates
    bridge = (ROOT / "desktop" / "ui" / "bridge.js").read_text(encoding="utf-8")
    assert 'invoke("pick_folder")' in bridge and 'invoke("restart_service")' in bridge
    assert 'invoke("check_updates")' in bridge and 'invoke("file_thumbnail"' in bridge


def test_the_window_appears_when_the_page_has_loaded_not_as_an_empty_window_before_it():
    window = desktop_source("window.rs")
    assert ".visible(false)" in window
    assert "PageLoadEvent::Finished" in window and "loaded(window.app_handle(), &window)" in window
    assert "a page that failed to load, or never drew, still gets its window" in window
    assert "fallback.show()" in window                 # and a page that never drew still gets its window


def test_windows_moves_its_menu_into_the_page_instead_of_the_native_chrome():
    menu = desktop_source("menu.rs")
    page = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    bridge = (ROOT / "desktop" / "ui" / "bridge.js").read_text(encoding="utf-8")
    window = desktop_source("window.rs")
    # the native menu bar is built for macOS only; elsewhere the page's header carries the commands
    assert 'if !cfg!(target_os = "macos") {' in menu
    assert 'listen("command"' in bridge and 'invoke("window_shortcut"' in bridge
    assert 'invoke("get_window_keys")' in bridge and 'window.addEventListener("keydown",' in bridge
    assert 'emit("command"' in window
    assert 'appCommand: (name)' in bridge and 'shortcuts: ()' in bridge
    assert 'desktop.platform !== "darwin"' in page and 'id = "app-menu"' in page
    assert 'popMenu(appMenu' in page and 'desktop.appCommand("quit")' in page


def test_windows_draws_its_own_title_bar_inside_the_page():
    window = desktop_source("window.rs")
    page = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    bridge = (ROOT / "desktop" / "ui" / "bridge.js").read_text(encoding="utf-8")
    css = (ROOT / "src/freehand/web/app.css").read_text(encoding="utf-8")
    assert ".decorations(false)" in window and "pub fn window_control" in desktop_source("bridge.rs")
    assert 'emit("window-maximized"' in window
    assert 'windowAction: (name)' in bridge and 'onMaximized: (listener)' in bridge
    assert 'control("win-min", "winMin"' in page and 'control("win-max", "winMax"' in page
    assert 'control("win-close", "close"' in page
    assert 'desktop.windowAction("maximize")' in page
    assert 'desktop.other :is(.brand, #head, #drawer > header) { -webkit-app-region: drag; }' in css


def test_the_desktop_ui_carries_the_freehandt_brand():
    bridge = (ROOT / "desktop" / "ui" / "bridge.js").read_text(encoding="utf-8")
    window = desktop_source("window.rs")
    page = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    i18n = (ROOT / "src/freehand/web/i18n.js").read_text(encoding="utf-8")
    assert 'product: "__FREEHAND_PRODUCT__"' in bridge
    assert "__FREEHAND_PRODUCT__" in window and "crate::package::PRODUCT_NAME" in window
    assert "window.freehandBrand = BRAND" in page and "favicon-freehandt.svg" in page
    assert "window.freehandBrand" in i18n
    mark = (ROOT / "src/freehand/web/favicon-freehandt.svg").read_text(encoding="utf-8")
    assert ">Ft</text>" in mark and "#0B0B0C" in mark


def test_native_dialogs_are_owned_by_the_main_window():
    bridge = desktop_source("bridge.rs")
    window = desktop_source("window.rs")
    # a parentless dialog can open behind the window, where the person never sees it
    assert bridge.count(".set_parent(window)") == 2                    # the folder picker and Save as
    assert "dialog.parent(&window)" in window                          # message and choice dialogs
    assert ".set_parent(window)" in window                             # the CLI chooser


def test_a_minimized_window_tells_the_page_so_the_sidebar_ring_rests():
    window = desktop_source("window.rs")
    page = (ROOT / "src/freehand/web/app.js").read_text(encoding="utf-8")
    assert "freehand-window-visibility" in window and "freehand-window-visibility" in page
    assert "window.is_minimized()" in window and "sync_minimized(app, window);" in window
    assert "webview.hide()" not in window and ".show()" not in window.split("fn sync_minimized")[1].split("\n}\n")[0]
    # WebView2 does not mark a minimized window's page hidden, so the page treats the shell's signal as hidden
    assert "const pageHidden = () => document.hidden || shellHidden;" in page
    assert "!pageHidden() && onScreen" in page and "pageHidden() && !working" in page


def test_the_notice_window_is_created_from_another_thread_so_ipc_keeps_answering():
    notices = desktop_source("notices.rs")
    show = notices.split("pub fn show")[1].split("\n}\n")[0]
    # notify runs on the main thread; building a WebView2 window inside that event-loop callback left the second
    # webview waiting forever for WebView2 and froze every later IPC call of the page. A thread of its own asks
    # the main thread to open it, the way the main window is opened.
    assert "std::thread::spawn" in show
    assert "crate::window::on_main(" in show
    assert "app.run_on_main_thread" not in show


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
