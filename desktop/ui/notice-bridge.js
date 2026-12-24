// The notice card's page hears new notices and says whether it has cards, whether the pointer is over one and
// what was clicked; nothing more. Tauri injects this before the page's own script.
(() => {
  const tauri = window.__TAURI__;
  if (!tauri) return;
  const invoke = tauri.core.invoke;
  const noticed = [], cleared = [];
  tauri.event.listen("notice", (event) => { for (const fn of noticed) fn(event.payload); });
  tauri.event.listen("clear", () => { for (const fn of cleared) fn(); });
  window.freehandNotice = {
    onNotice: (listener) => noticed.push(listener),
    onClear: (listener) => cleared.push(listener),
    resize: (height) => invoke("notice_resize", { height: Number(height) || 0 }).catch(() => {}),
    open: (id) => invoke("notice_open", { id: String(id || "") }).catch(() => {}),
    pointer: (over) => invoke("notice_pointer", { over: Boolean(over) }).catch(() => {}),
  };
})();
