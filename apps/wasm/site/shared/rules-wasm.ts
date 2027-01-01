import init, { type InitOutput } from "../wasm/rules.js";

let initialization: Promise<InitOutput> | undefined;

export function initializeRules(): Promise<InitOutput> {
  return initialization ??= init();
}
