import { netSourceUrl } from "../standard-net";

const wasm: typeof WebAssembly & { Suspending?: unknown; promising?: unknown } = WebAssembly;

export const environment = {
  userAgent: navigator.userAgent,
  jspi: {
    Suspending: typeof wasm.Suspending === "function",
    promising: typeof wasm.promising === "function",
  },
  crossOriginIsolated,
  timeOriginMs: performance.timeOrigin,
};

const statusField = document.querySelector<HTMLElement>("#status")!;
const reportField = document.querySelector<HTMLTextAreaElement>("#report")!;
document.querySelector<HTMLAnchorElement>("#network-source")!.href = netSourceUrl;

export function requireJspi() {
  const { Suspending, promising } = environment.jspi;
  if (!(Suspending && promising)) throw new Error("このブラウザは WebAssembly JSPI に対応していません。");
}

export function describeError(error: unknown): string {
  if (!(error instanceof Error)) return String(error);
  const message = error.toString();
  if (!error.stack) return message;
  return error.stack.startsWith(message) ? error.stack : `${message}\n${error.stack}`;
}

export function showStatus(text: string) {
  statusField.textContent = text;
}

export function showResult(report: { pass: boolean }, status: string) {
  showStatus(status);
  reportField.value = JSON.stringify(report, null, 2);
  reportField.dataset.done = "true";
}
