import { defineConfig } from "vite";
import preact from "@preact/preset-vite";
import { readFileSync } from "node:fs";

const { version } = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8"));

// Relative asset paths so the same build works inside the desktop app.
export default defineConfig({
  base: "./",
  plugins: [preact()],
  define: { __APP_VERSION__: JSON.stringify(version), __WEB__: "false" },
  build: {
    // phones a few years old have to run it too
    target: ["es2020", "safari14", "chrome87"], sourcemap: false, assetsInlineLimit: 0, chunkSizeWarningLimit: 400,
    // the app itself, and the light page for phones and tablets
    rollupOptions: { input: { index: "index.html", phone: "phone.html" } },
  },
  server: {
    port: 5173,
    strictPort: true,
    proxy: { "/api": "http://127.0.0.1:8777", "/pack": "http://127.0.0.1:8777" },
  },
});
