# Underglow website

The page at https://underglow.fayber.dev. Vite with plain TypeScript, no framework, and Archivo served from the site itself.

```sh
npm ci
npm run dev           # http://127.0.0.1:5330
npm run build         # typecheck, then build into dist/
scripts/publish.sh    # production build with SITE_BASE=/, synced into /var/www/underglow
```

The app screenshots in `src/img/` show the app's own pages (`npm run dev` in the repo root) with the
real item catalog and the real pictures the app reads from an installed game, in place of the placeholders of
`src/mock.ts`. Player names and numbers on the Stats page are made up. The pictures from the game are not part of
this repo; only the finished screenshots are. They are taken at 1280 x 800 and saved as WebP at 1x and 2x. `public/og-2.jpg` is the hero at 1200 x 630;
give it a new name when it changes, because Cloudflare caches it.

The top of the page is one 3D scene (`src/scene/stage.ts`, three.js, loaded after the page): the name lit from
below on a wet floor, then the app screenshots as windows with their own lights. `src/show.ts` moves the camera
with the scroll position and connects the buttons. `src/snap.ts` makes the page rest only on the checkpoints: one
wheel notch, swipe or key press glides to the next window. `src/scene/word.ts` holds the letter outlines of Archivo.

Screen sizes: the page decides the layout, the camera follows. Each step has an empty `[data-slot]` box that
`src/style.css` places (text left and picture right on wide screens, picture over text on tall and squarish ones),
and the stage frames its picture into exactly that box. So change layouts in the CSS only; do not add per-size camera
numbers.
Without WebGL or scripting the same content shows as a plain page with images (`html.no-gl`), and with reduced
motion the camera jumps between still views.

Hosting: nginx on the Oracle VPS serves `/var/www/underglow` with `deploy/nginx.conf`, reached through the
Cloudflare tunnel (proxied CNAME `underglow`). Reinstall the vhost only when that file changes.

## Traffic counts

The server-side report at `/var/lib/site-traffic/report.txt` shows daily page requests and
installer link requests. The production build points the visible installer links at `/get/v<version>`.
nginx counts the request and redirects to the matching GitHub release. Update feeds and preview links go directly
to GitHub. Counts cover the redirect, since GitHub handles the transfer after that.

The nginx traffic log in `/var/log/site-traffic/underglow.log` records time, event type, path and IP address.
nginx uses Cloudflare's visitor address for requests from the local tunnel and the connecting address otherwise.
Create `/var/log/site-traffic` before installing the vhost. The Playground deployment documents report generation
and log rotation.
