// What the page cannot do by itself: ask the system for a folder, hear the application menu, raise a hand when a
// turn ends in the background, show its own notice and come to the front when it is clicked, and know where a
// dropped file is. Everything else goes through the same local API the browser uses.
// Tauri injects this as an initialization script before the page's own scripts and runs it in the page's world;
// it installs the `window.freehandDesktop` the Electron preload used to expose, over Tauri's IPC.
(() => {
  const tauri = window.__TAURI__;
  if (!tauri) return;
  const invoke = tauri.core.invoke;
  const listen = tauri.event.listen;
  const PLATFORM = "__FREEHAND_PLATFORM__";
  const DROP_LIMIT = 21_000_000;                       // above the 20 MB image limit; larger files only report size

  const maximizedListeners = [], commandListeners = [], queued = [];
  listen("window-maximized", (event) => { for (const fn of maximizedListeners) fn(Boolean(event.payload)); });
  listen("command", (event) => {
    const { name, value } = event.payload || {};
    if (commandListeners.length) for (const fn of commandListeners) fn(name, value);
    else queued.push([name, value]);
  });

  // Files dropped on the window: Tauri sees the drop first, so the page receives the DOM events a browser would
  // give it, with the real content and the path on disk behind each File.
  const paths = new WeakMap();
  let dragging = null;
  const point = (position) => ({
    x: position ? position.x / (window.devicePixelRatio || 1) : 0,
    y: position ? position.y / (window.devicePixelRatio || 1) : 0,
  });
  const transfer = (files) => {
    const data = new DataTransfer();
    for (const file of files) data.items.add(file);
    return data;
  };
  const fire = (type, position, data, extra = {}) => {
    const { x, y } = point(position);
    const target = document.elementFromPoint(x, y) || document.documentElement;
    target.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y,
      dataTransfer: data, ...extra }));
  };
  const named = (list) => transfer(list.map((path) => new File([], String(path).split(/[\\/]/).pop() || "file")));
  const bytes = (item) => {
    if (typeof item.data !== "string") return new Uint8Array(Math.min(item.size || 0, DROP_LIMIT));
    const raw = atob(item.data), out = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
    return out;
  };
  const drop = async (list, position) => {
    let answer = { shift: false, files: [] };
    try { answer = await invoke("drop_files", { paths: list }); } catch { /* nothing attached */ }
    const files = (answer.files || []).map((item) => {
      const file = new File([bytes(item)], item.name, { type: item.type || "" });
      paths.set(file, item.path);
      return file;
    });
    fire("drop", position, transfer(files), { shiftKey: Boolean(answer.shift) });
  };
  const current = tauri.webview && tauri.webview.getCurrentWebview && tauri.webview.getCurrentWebview();
  if (current && current.onDragDropEvent) {
    current.onDragDropEvent((event) => {
      const payload = event.payload || {};
      if (payload.type === "enter") {
        dragging = named(payload.paths || []);
        fire("dragenter", payload.position, dragging);
      } else if (payload.type === "over") {
        fire("dragover", payload.position, dragging || transfer([]));
      } else if (payload.type === "leave") {
        fire("dragleave", payload.position, dragging || transfer([]));
        dragging = null;
      } else if (payload.type === "drop") {
        dragging = null;
        void drop(payload.paths || [], payload.position);
      }
    });
  }

  // Window shortcuts: wherever there is no native menu bar (Windows, Linux) they live on the window, read from
  // the same state the menu used, and the page must not see these keystrokes twice.
  const MODIFIERS = ["control", "meta", "alt", "shift"];
  let keys = new Map();
  const setKeys = (list) => { keys = new Map(Array.isArray(list) ? list : []); };
  listen("window-keys", (event) => setKeys(event.payload));
  invoke("get_window_keys").then(setKeys).catch(() => {});
  window.addEventListener("keydown", (event) => {
    if (event.defaultPrevented || event.isComposing || (!event.ctrlKey && !event.metaKey && !event.altKey)) return;
    const key = String(event.key || "").toLowerCase();
    if (!key || MODIFIERS.includes(key)) return;
    const pressed = [
      ...(event.ctrlKey || event.metaKey ? ["mod"] : []), ...(event.altKey ? ["alt"] : []),
      ...(event.shiftKey ? ["shift"] : []), key,
    ].join("+");
    if (!keys.has(pressed)) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    invoke("window_shortcut", { pressed }).catch(() => {});
  }, true);

  window.freehandDesktop = {
    platform: PLATFORM,
    product: "__FREEHAND_PRODUCT__",
    pickFolder: () => invoke("pick_folder"),
    shortcuts: () => invoke("get_shortcuts"),
    windowAction: (name) => invoke("window_control", { action: String(name) }),
    onMaximized: (listener) => {
      maximizedListeners.push(listener);
      invoke("window_maximized").then((value) => listener(Boolean(value))).catch(() => {});
    },
    appCommand: (name) => invoke("app_command", { name: String(name) }),
    setShortcuts: (values) => invoke("set_shortcuts", { keys: values }),
    saveAs: (name) => invoke("save_as", { name: String(name) }),
    restartService: () => invoke("restart_service"),
    checkUpdates: () => invoke("check_updates"),
    saveUIState: (changes) => invoke("save_ui_state", { changes }),
    ackUIState: (changes) => invoke("ack_ui_state", { changes }),
    lastFolder: () => invoke("last_folder"),
    rememberFolder: (folder) => invoke("remember_folder", { folder: folder === null ? null : String(folder) }),
    attention: () => invoke("attention"),
    focus: () => invoke("focus_window"),
    notify: (title, body, id, look) => invoke("notify", { title: String(title || ""), body: String(body || ""),
      id: String(id || ""),
      look: { ok: Boolean(look?.ok), dark: Boolean(look?.dark), lang: String(look?.lang || "") } }),
    // a file dropped on the page or picked: its path on disk ("" for one that has none, such as pasted data)
    pathFor: (file) => paths.get(file) || "",
    thumbnailFor: async (file) => {
      const path = paths.get(file);
      if (!path) return "";
      try { return await invoke("file_thumbnail", { path }); } catch { return ""; }
    },
    onCommand: (listener) => {
      commandListeners.push(listener);
      for (const [name, value] of queued.splice(0)) listener(name, value);
    },
  };
})();
