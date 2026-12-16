import { resolve } from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  root: "ui",
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/target/**"] },
  },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "safari16",
    sourcemap: false,
    rollupOptions: {
      // The HUD, and the click-through highlight shown before Darling acts in an app.
      input: {
        main: resolve(__dirname, "ui/index.html"),
        overlay: resolve(__dirname, "ui/overlay.html"),
      },
    },
  },
});
