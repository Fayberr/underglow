import { defineConfig } from "vite";
import { resolve } from "node:path";

const root = import.meta.dirname;
const base = process.env.SITE_BASE ?? "./";

export default defineConfig({
  // Relative by default so a build opens from any folder. Production: SITE_BASE=/ (see scripts/publish.sh),
  // so 404.html also finds its assets on nested URLs.
  base,
  plugins: [{
    name: "installer-links",
    apply: "build",
    // The production nginx host counts these redirects. Preview links and the JSON-LD still point at GitHub.
    transformIndexHtml(html) {
      if (base !== "/") return html;
      return html.replace(
        /href="https:\/\/github\.com\/Fayberr\/underglow\/releases\/download\/(v[0-9]+\.[0-9]+\.[0-9]+)\/Underglow_[0-9.]+_x64-setup\.exe"/g,
        'href="/get/$1"',
      );
    },
  }],
  build: {
    target: "es2022",
    rollupOptions: { input: { index: resolve(root, "index.html"), 404: resolve(root, "404.html") } },
  },
  server: { host: "127.0.0.1", port: 5330 },
  preview: { host: "127.0.0.1", port: 5331 },
});
