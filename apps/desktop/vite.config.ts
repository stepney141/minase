import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  resolve: {
    dedupe: ["shogiground", "chart.js"],
  },
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
  },
});
