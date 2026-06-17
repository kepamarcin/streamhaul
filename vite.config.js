import { defineConfig } from "vite";

// Konfiguracja pod Tauri: stały port, brak ukrywania błędów HMR.
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "esnext",
    minify: "esbuild",
  },
});
