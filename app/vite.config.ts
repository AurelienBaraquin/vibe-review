import { defineConfig } from "vite";
import { resolve } from "node:path";

// Windows: settings (index.html), floating pill (pill.html), freeze & draw (overlay.html).
export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        settings: resolve(__dirname, "index.html"),
        pill: resolve(__dirname, "pill.html"),
        overlay: resolve(__dirname, "overlay.html"),
        note: resolve(__dirname, "note.html"),
        preview: resolve(__dirname, "preview.html"),
      },
    },
  },
});
