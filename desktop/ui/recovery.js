// The recovery page: shows why the local service could not start, and reports which way out was chosen.
(() => {
  const bridge = window.freehandRecovery;
  if (!bridge) return;
  document.getElementById("detail").textContent = String(bridge.detail || "");
  const install = document.getElementById("install");
  install.textContent = "To install from a source checkout, run:\n\n" + String(bridge.install || "");
  const choose = (choice) => { bridge.choose(choice); };
  document.getElementById("retry").addEventListener("click", () => choose("retry"));
  document.getElementById("cli").addEventListener("click", () => choose("cli"));
  document.getElementById("data").addEventListener("click", () => choose("data"));
  document.getElementById("help").addEventListener("click", () => {
    install.hidden = false;
    install.scrollIntoView();
  });
  document.getElementById("quit").addEventListener("click", () => choose("quit"));
  document.getElementById("retry").focus();
})();
