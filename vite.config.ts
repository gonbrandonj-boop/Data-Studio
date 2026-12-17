import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Tauri expects a fixed dev port and must not clear its console output.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**"] } },
  // The model viewer's chunk is mostly three.js and loads only when a model opens; the limit keeps it and the startup
  // chunk under the warning.
  build: { target: "es2022", sourcemap: false, chunkSizeWarningLimit: 650 },
});
