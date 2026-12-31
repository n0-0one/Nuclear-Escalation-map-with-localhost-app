// The version without a download: `npm run build:web`. The engine (crates/web,
// compiled to WebAssembly) and the map data are put next to it afterwards; see
// tools/build-web.sh.
import { defineConfig, mergeConfig, type Plugin } from "vite";
import base from "./vite.config";

const TITLE = "Nuclear Thunder Live - live map for War Thunder's Nuclear Escalation";
const ABOUT = "Live map of your Nuclear Escalation battle in the browser: destroyed air defences, convoys and strike targets. Nothing to install.";
const head: Plugin = {
  name: "web-head",
  transformIndexHtml: (html) =>
    html.replace(/<title>.*<\/title>/, `<title>${TITLE}</title>\n    <meta name="description" content="${ABOUT}" />\n    <meta property="og:title" content="${TITLE}" />\n    <meta property="og:description" content="${ABOUT}" />`),
};
const { build: _, ...rest } = base as Record<string, any>;
export default mergeConfig(rest, defineConfig({
  plugins: [head],
  define: { __WEB__: "true" },
  build: { target: "es2022", outDir: "dist-web", assetsInlineLimit: 0, rollupOptions: { input: "index.html" } },
}));
