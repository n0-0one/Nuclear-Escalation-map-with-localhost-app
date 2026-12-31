// The version without a download: `npm run build:web`. The engine (crates/web,
// compiled to WebAssembly) and the map data are put next to it afterwards; see
// tools/build-web.sh.
import { defineConfig, mergeConfig, type Plugin } from "vite";
import base from "./vite.config";

const TITLE = "Nuclear Thunder Live - live map for War Thunder's Nuclear Escalation";
const ABOUT = "Live map of your Nuclear Escalation battle in the browser: destroyed air defences, convoys and strike targets. Nothing to install.";
const SITE = "https://n0-0one.github.io/Nuclear-Escalation-map-with-localhost-app/";
/** What search engines, chats and phones want to know about the page. */
const HEAD = `<title>${TITLE}</title>
    <meta name="description" content="${ABOUT}" />
    <meta property="og:title" content="${TITLE}" />
    <meta property="og:description" content="${ABOUT}" />
    <meta property="og:url" content="${SITE}" />
    <meta property="og:image" content="${SITE}preview.jpg" />
    <meta name="twitter:card" content="summary_large_image" />
    <meta name="theme-color" content="#101012" />
    <meta name="mobile-web-app-capable" content="yes" />
    <meta name="apple-mobile-web-app-capable" content="yes" />
    <meta name="apple-mobile-web-app-title" content="Thunder Live" />
    <link rel="apple-touch-icon" href="./touch-icon.png" />`;
const page: Plugin = {
  name: "web-page",
  transformIndexHtml: {
    order: "pre", // before the scripts in it are looked up
    handler: (html) =>
      html
        .replace(/<title>.*<\/title>/, HEAD)
        .replace('content="width=device-width, initial-scale=1"', 'content="width=device-width, initial-scale=1, viewport-fit=cover"')
        .replace("/src/main.tsx", "/src/web/entry.ts"),
  },
};
const { build: _, ...rest } = base as Record<string, any>;
export default mergeConfig(rest, defineConfig({
  plugins: [page],
  define: { __WEB__: "true" },
  // the engine itself needs a browser from 2022 or newer
  build: { target: ["es2021", "safari15", "chrome100", "firefox100"], outDir: "dist-web", assetsInlineLimit: 0, rollupOptions: { input: "index.html" } },
}));
