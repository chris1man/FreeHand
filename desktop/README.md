# Freehand desktop

A window around `freehand web`. The shell is [Tauri 2](https://tauri.app): a small Rust program over the system's
webview (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) — no Electron, no Chromium and no Node.js in
the installed app. The desktop product is called **Freehandt** (install folder, shortcut, application menu and its own
state folder) so it sits beside the Electron build; the CLI (`freehand`) and the page keep the Freehand name. It has no agent logic: released builds include the CLI, while a development checkout prefers its
own `.venv` CLI, then a bundled or installed `freehand`. It asks for the background server (`freehand web
--background`, which starts one when there is none) and shows its page. Sessions, settings and credentials are the
ones the terminal uses (`~/.freehand`), so a session started in one can be continued in the other.

The server outlives the app: quitting the app, or closing its window, leaves running turns running, and opening it
again shows them where they are. It is found through `~/.freehand/web.json` (address and token, readable by your
account only), ends by itself after ten minutes with nothing running and no window open, and is replaced by the
next start when Freehand was updated, unless something is running in it.

```
desktop app (Tauri)  ──asks──▶  freehand web --background  ──▶  http://127.0.0.1:<port>/?token=…
        │                                   │
        └──────── shows the page ◀──────────┘   src/freehand/web/ (the same page a browser gets)
```

The app starts in **No project** when no folder was selected before. Each new session then gets a persistent
working directory under `~/.freehand/workspaces/`; reopening a session keeps its files. Select a project or
**No project** in the sidebar to switch. The selection is remembered across app restarts.

Local Markdown file links in replies open in the default application. The adjacent `⋯` or right-click menu
provides **Show in Finder**, **Open in Preview** (PDFs and images on macOS), **Download**, and **Copy path**.
These actions use the shared local server API, so they also work in `freehand web`; no desktop bridge is needed.

## Supported platforms

Desktop release builds target **macOS (Apple Silicon and Intel)** and **Linux x64** (AppImage, deb and rpm).
RPM packages are intended for Fedora users; the build matrix does not test every Linux distribution.
**Windows x64 Preview** is available from source. From a local checkout on Windows run `npm ci` and `npm run dist`
in `desktop/` to build an unsigned NSIS installer for local use (Rust with the MSVC toolchain and the Visual Studio
C++ build tools are needed; WebView2 is the system's, installed with the installer only if missing). Sessions on
Windows need [Git for Windows](https://git-scm.com/download/win); see [docs/windows.md](../docs/windows.md).
The published 0.1.x macOS previews are ad-hoc signed, not Developer ID signed/notarized; install them manually.
See the update and release requirements below.

## Install the RPM on Fedora

Download the `freehand-desktop-VERSION.x86_64.rpm` asset from
[GitHub Releases](https://github.com/microsoft/FreeHand/releases) when available, replacing `VERSION` below with
that release's version. Install it with dnf so dependencies and installed files are managed by the system:

```sh
sudo dnf install ./freehand-desktop-VERSION.x86_64.rpm
rpm -q freehand-desktop                  # show the installed version
sudo dnf remove freehand-desktop         # uninstall the app
```

Launch **Freehand** from your desktop's application menu. The package includes the CLI; no separate Python or Node
installation is needed. A newer downloaded RPM can be installed with the same `dnf install ./...rpm` command.
These are standalone release assets, not a configured dnf repository. Uninstalling the package does not delete your
sessions and credentials in `~/.freehand`.

## Run from source

Needs Node 22.12 or later, a Rust toolchain (stable; on Windows the MSVC one with the C++ build tools) and, on Linux,
Tauri's system libraries (`libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`). In a
development build the shell uses this checkout's `.venv` CLI (`uv sync`), so `freehand` does not need to be
installed; `FREEHAND_BIN=/path/to/freehand` picks a particular build.

```bash
cd desktop
npm install
npm start          # builds and runs the shell against the checkout (FREEHAND_BIN=... npm start to point it elsewhere)
npm run app        # bundles the CLI, builds the debug shell, then smoke-tests it
npm run smoke      # loads the page in the debug binary, prints one JSON line about it, quits
```

`npm start` runs the checkout's CLI from `uv sync`, whose server serves the UI files in `src/freehand/web/`;
reopen or reload the window after editing them. Authentication and API requests go to the shared service, so
running turns and terminals keep working.

`npm run smoke` uses an empty temporary Freehand home and a temporary profile (never the open app's state), and
stops its own background service. It checks the page loaded, the bridge is present, the header menu is there and
that `Ctrl+K` opens the command palette.

## Build the app

```bash
npm run app        # debug shell binary at src-tauri/target/debug/freehand-desktop(.exe), smoke-tested
npm run dist       # self-contained CLI, then the installers listed below
```

`npm run app` is a development build: it is not signed and must not be distributed as a release.

A reply that finishes while the app is in the background is announced by Freehand's own card in the top right
corner (`ui/notice.html`), not a system notification: macOS delivers none to a build without an Apple team
signature. A click on the card opens its session. The card's window is frameless, transparent, always on top and
click-through wherever no card is.

## Build installers

Build on the target OS/architecture so the bundled CLI matches the shell. Linux builds also need `rpmbuild` and
xz: install `rpm xz-utils` with apt on Ubuntu, or `rpm-build xz` with dnf on Fedora. The release workflow installs
these build tools on its Ubuntu x64 runner.

```bash
npm run dist       # bundle:cli, tauri build, name-installer.js
```

Outputs are in `desktop/src-tauri/target/release/bundle/`:

- Windows x64: `nsis/Freehandt-Beta-Setup-<version>.exe` (renamed from Tauri's `*-setup.exe` by
  `scripts/name-installer.js`), plus an MSI; the installer is per-user (`%LOCALAPPDATA%\Freehandt`).
- macOS: `dmg/*.dmg` (Apple Silicon and Intel) and `macos/Freehandt.app`.
- Linux x64: `deb/*.deb`, `rpm/*.rpm`, `appimage/*.AppImage`.

`build/icon.png` is the logo's square icon, edge to edge, for Linux and Windows. `build/icon-mac.png` is the same
icon at 824 of 1024 pixels with a soft shadow, the margin every macOS icon has: without it the Dock's icon looks
larger than its neighbours. Both are generated from `src/freehand/web/favicon.svg`; regenerate them from the
repository root with `uv run --no-project desktop/scripts/render-icons.py`. The Tauri icon set
(`src-tauri/icons/`) comes from `build/icon.png` with `npx tauri icon build/icon.png -o src-tauri/icons`; the notice
card uses `ui/icon.png`, a copy of the same file.

Updating an installed Windows build: the running service and window hold `freehand.exe` and the shell executable
open, and Windows then keeps the old bytes while the rest is replaced (a new page talking to an old service).
`npm run install:win` closes the service when it is idle, closes the window, runs the installer and starts
Freehandt again; by hand, quit Freehandt, end `freehand.exe` in Task Manager, run the setup and open Freehandt.

For signed distribution, supply your Developer ID and notarization credentials and run the explicit release
workflow described below. Locally built installers default to the preview channel; merely building an installer
does not establish a working public update feed.

## What the app adds to the page

`ui/bridge.js` is injected as Tauri's initialization script before the page's own scripts and gives the page the
same small `window.freehandDesktop` the Electron preload used to expose:

- `pickFolder()`: the system's folder dialog, for "Open another folder…" (in a browser that asks for a path
  instead). The folder is where the app starts next time.
- `lastFolder()` and `rememberFolder(folder)`: read and save the selected project, with `null` for **No project**.
- `onCommand(listener)`: the application menu. File has New Session (`⌘N`), Open Folder… (`⌘O`) and Go Anywhere
  (`⌘K`, the same switcher as the page); Settings… (`⌘,`) is in the app menu on macOS and in File elsewhere. On
  Windows and Linux there is no native menu bar: the page's header carries the same commands and the shell handles
  their keyboard shortcuts on the window.
- `attention()`: called when a turn ends while the window is not in front; the Dock icon gets a badge (the taskbar
  entry flashes on Windows and Linux) until the window is looked at again.
- `notify(...)`: the notice card; `pathFor(file)` and `thumbnailFor(file)`: the path (and, on Windows, the shell's
  thumbnail) of a file dropped on the window.
- `shortcuts()` / `setShortcuts(keys)`, `windowAction(name)`, `onMaximized(listener)`, `saveAs(name)`,
  `restartService()`, `checkUpdates()`, `saveUIState(changes)` / `ackUIState(changes)` and `appCommand(name)`.

The shell's commands are reachable only from the local service's page:
`src-tauri/capabilities/main.json` grants them to the `main` window for `http://127.0.0.1:*` only. The notice and recovery pages are local and have their own
minimal capabilities. On macOS the window has no title bar: its buttons sit over the sidebar and the top edge of
the page drags the window; on Windows and Linux the page draws the whole top edge. The window's size and place are
remembered. Links open in the default browser; the window never navigates away from the local page.

## Self-contained workbench builds

Release packages include a frozen Python CLI under the app's resources (`freehand/freehand.exe` on Windows,
`freehand/freehand` elsewhere); end users do not need Python, uv, Node or a separately installed `freehand`.
`FREEHAND_BIN` still overrides it for development. Building from source requires uv, Node 22.12+, Rust and the
target OS/architecture:

```sh
cd desktop
npm ci
npm run app                 # bundle CLI, then build and smoke-test the debug shell
npm run dist                # bundle CLI, then the installers
```

`bundle:cli` (`scripts/bundle-cli.js`, the same on every platform) uses PyInstaller and collects only package
code/resources, never a user's home or credentials. A fresh checkout that only compiles the crate (for example
`cargo test`) does not need the bundle: `build.rs` creates the resource folder when it is missing.

### Release and update channels

The manual **Desktop release** workflow builds native macOS arm64/x64 and Linux artifacts only (Tauri bundles on
`macos-15`, `macos-15-intel` and `ubuntu-24.04`). Signed macOS builds fail closed without `MAC_CSC_LINK`,
`MAC_CSC_KEY_PASSWORD`, `APPLE_API_KEY_CONTENT`, `APPLE_API_KEY_ID`, and `APPLE_API_ISSUER` secrets. The certificate
is passed to Tauri as `APPLE_CERTIFICATE`/`APPLE_CERTIFICATE_PASSWORD`, and the App Store Connect key as
`APPLE_API_ISSUER`/`APPLE_API_KEY` (a private file, never logs). The workflow verifies code signing and
notarization before accepting signed artifacts. `allow_unsigned=true` is an explicit exception for **preview**
builds only; stable builds cannot use it.

`channel` is embedded in the installed application (`FREEHAND_UPDATE_CHANNEL` at build time, else
`freehandUpdateChannel` in `package.json`):

- **preview** (default): discovers public GitHub releases including prereleases, even when their version is plain
  `0.2.0` rather than `0.2.0-beta.1`. Discovery considers the latest 100 releases and compares Semantic Versions.
- **stable**: uses GitHub's latest stable release and excludes both GitHub prereleases and prerelease version strings.

Neither channel offers an older or equal version. A channel is selected at build time, not inferred from the version
suffix. There is no periodic background polling and nothing is downloaded without confirmation.

Publishing is an explicit workflow input and creates **one draft** after the shared CI checks and all three native
builds succeed. The bundlers name their files after the product, binary and architecture
(`Freehand_0.2.0_aarch64.dmg`, `freehand-desktop_0.2.0_amd64.deb`, `Freehand_0.2.0_x64-setup.exe`, ...). The
publishing job stages the collected installers into a fresh directory and renames them to the published asset
names the app looks for: `Freehand-<version>-arm64.dmg`, `Freehand-<version>.dmg`, `Freehand-<version>.AppImage`,
`freehand-desktop_<version>_amd64.deb`, `freehand-desktop-<version>.x86_64.rpm`, and `Freehand-Setup-<version>.exe`
for a Windows installer (optional; the release matrix has no Windows runner — `Freehandt-Beta-Setup-*.exe` from a
local build maps to it). Staging refuses a missing or duplicate installer; the publish step refuses anything but
that staged set, an existing release, or a tag on another commit. Review the draft, keep its prerelease flag
consistent with `channel`, and test it before publishing. See [releasing](../docs/releasing.md). The official
repository and the asset names are fixed in `src-tauri/src/updates.rs` and `scripts/release-desktop.js` (a test keeps
them equal); forks must change these as well as `package.json` before distributing their own installers.

### Checking and installing updates

Use **Settings → Help → Check for updates** in an installed release. Installed builds also check once shortly after
startup; development builds (`cargo` debug, `npm start`, `npm run app`) do not check.

The Tauri shell has no in-place updater. Like Windows before it, every platform offers the official installer for
this computer and the person replaces the app with it:

- Only the asset whose name and GitHub download URL match the release exactly is offered:
  `Freehand-Setup-<version>.exe` (Windows x64), `Freehand-<version>-arm64.dmg` or `Freehand-<version>.dmg` (macOS),
  `Freehand-<version>.AppImage`, `freehand-desktop_<version>_amd64.deb` or `freehand-desktop-<version>.x86_64.rpm`
  (Linux). A missing or unsupported package links to the release page, never a package for another architecture or
  from another host.
- The dialog names the version; **Later** postpones. Nothing is downloaded by the app and nothing is installed in
  place. Finish running tasks and close Freehand before replacing it, as the dialog says.
- Discovery failures are not reported as “up to date”.

The app offers startup retry, a CLI picker, data-folder access, installation help and quit on its recovery page
(`ui/recovery.html`) when the local service cannot start. The server stores drafts/preferences independently of the
HTTP port. Desktop changes also have a private local write-ahead backup until the service acknowledges them. Service
restart preserves saved conversations and drafts, refuses to interrupt model turns, and closes integrated
terminals. The app's own files (`state.json` — window place, last folder, shortcuts, open session — and
`draft-recovery.json`) are in its own user-data folder, `%APPDATA%\Freehandt` / `~/Library/Application Support/Freehandt`
/ `~/.config/Freehandt`, beside the Electron shell's `Freehand` folder so both can run side by side without
overwriting each other; ordinary session/credential data remains under `FREEHAND_HOME` (normally `~/.freehand`).

Known gaps of this shell compared with the Electron one: on macOS the shell does not generate document thumbnails
yet (dropped PDFs and office documents keep their icon); in-place macOS/Linux updates are replaced by the manual
installer download above.

See [the workbench guide](../docs/workbench.md) for all panels and their safety/compatibility boundaries.
