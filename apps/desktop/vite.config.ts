import { defineConfig } from "vite";

export default defineConfig({
  resolve: { dedupe: ["shogiground", "chart.js"] },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true },
});
