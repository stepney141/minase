import { invoke } from "@tauri-apps/api/core";
import { setLanguage, type Language } from "@stepney141/minase-chushogi-ui/i18n";

interface BootConfig {
  selfTest: boolean;
  language: Language;
}

const errors: string[] = [];
window.addEventListener("error", (event) => errors.push(event.message || "Resource error"), true);
window.addEventListener("unhandledrejection", (event) => errors.push(String(event.reason)));

async function boot(): Promise<void> {
  const config = await invoke<BootConfig>("get_boot_config");
  let report;
  try {
    setLanguage(config.language);
    document.documentElement.lang = config.language;
    const { runProbe } = await import("./ui-probe");
    report = await runProbe(config.language);
  } catch (error) {
    errors.push(String(error));
    report = {
      initialPieces: 0, movedPieces: 0, boardChanged: false,
      canvasWidth: 0, canvasHeight: 0, nontransparentPixels: 0,
      pixelsChanged: false, languageMatches: false,
    };
    if (!config.selfTest) throw error;
  }
  if (config.selfTest) {
    await invoke("report_webview_probe", { report: { ...report, errors } });
  }
}

void boot();
