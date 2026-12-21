import { defineConfig } from "vite";

const isolationHeaders = {
  "Cross-Origin-Opener-Policy": "same-origin",
  "Cross-Origin-Embedder-Policy": "require-corp",
};

export default defineConfig({
  clearScreen: false,
  // Never watch the Rust side: on Windows the build locks the .exe files in target/ and the
  // watcher dies with EBUSY.
  server: { port: 1420, strictPort: true, headers: isolationHeaders, watch: { ignored: ["**/src-tauri/**"] } },
  preview: { headers: isolationHeaders },
  build: { target: "es2022", rollupOptions: { input: { main: "index.html", settings: "settings.html" } } },
});
