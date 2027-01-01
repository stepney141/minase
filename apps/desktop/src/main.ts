/// <reference types="vite/client" />
import "@stepney141/minase-chushogi-ui/styles.css";
import "./desktop.css";
import { mountDesktopApp } from "./app";
import { isTauri, tauriBackend } from "./tauri-backend";

export const APP_DISPLAY_NAME = "Minase";
const root = document.getElementById("app");
if (root !== null && isTauri()) {
  void mountDesktopApp(root, tauriBackend, {
    reload: () => window.location.reload(),
    readClipboard: () => navigator.clipboard.readText(),
    writeClipboard: text => navigator.clipboard.writeText(text),
    createAudioContext: () => new AudioContext(),
  }).then(app => window.addEventListener("pagehide", () => app.destroy(), {once:true}))
    .catch(error => { root.textContent = error instanceof Error ? error.message : String(error); });
}
