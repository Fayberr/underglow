import { defineConfig } from "vite";
import { resolve } from "node:path";

const root = import.meta.dirname;

export default defineConfig({
  // Relative by default so a build opens from any folder. Production: SITE_BASE=/ (see scripts/publish.sh),
  // so 404.html also finds its assets on nested URLs.
  base: process.env.SITE_BASE ?? "./",
  build: {
    target: "es2022",
    rollupOptions: { input: { index: resolve(root, "index.html"), 404: resolve(root, "404.html") } },
  },
  server: { host: "127.0.0.1", port: 5330 },
  preview: { host: "127.0.0.1", port: 5331 },
});
