import { defineConfig } from "vite";

const isolationHeaders = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true, headers: isolationHeaders },
  preview: { headers: isolationHeaders },
  build: { target: "es2022", rollupOptions: { input: { main: "index.html", settings: "settings.html" } } },
});
