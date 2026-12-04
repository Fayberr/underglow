# Underglow website

The page at https://underglow.fayber.dev. Vite with plain TypeScript, no framework, Archivo served from the
site itself, no tracking and no cookies.

```sh
npm ci
npm run dev           # http://127.0.0.1:5330
npm run build         # typecheck, then build into dist/
scripts/publish.sh    # production build with SITE_BASE=/, synced into /var/www/underglow
```

The app screenshots in `src/img/` come from the app's sample-data mode (`npm run dev` in the repo root),
taken at 1280 x 800 and saved as WebP at 1x and 2x. `public/og-2.jpg` is the hero at 1200 x 630;
give it a new name when it changes, because Cloudflare caches it.

The top of the page is one 3D scene (`src/scene/stage.ts`, three.js, loaded after the page): the name lit from
below on a wet floor, then the app screenshots as windows with their own lights. `src/show.ts` moves the camera
with the scroll position and connects the buttons. `src/scene/word.ts` holds the letter outlines of Archivo.
Without WebGL or scripting the same content shows as a plain page with images (`html.no-gl`), and with reduced
motion the camera jumps between still views.

Hosting: nginx on the Oracle VPS serves `/var/www/underglow` with `deploy/nginx.conf`, reached through the
Cloudflare tunnel (proxied CNAME `underglow`). Reinstall the vhost only when that file changes.
