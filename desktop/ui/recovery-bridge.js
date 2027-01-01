// The recovery page shows why the local service could not start and reports which way out the person chose.
(() => {
  const tauri = window.__TAURI__;
  if (!tauri) return;
  window.freehandRecovery = {
    detail: __FREEHAND_DETAIL__,
    install: __FREEHAND_INSTALL__,
    choose: (choice) => tauri.core.invoke("recovery_choice", { choice: String(choice || "") }),
  };
})();
