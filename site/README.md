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
taken at 1280 x 800 and saved as WebP at 1x and 2x. `public/og.jpg` is the hero at 1200 x 630.

Hosting: nginx on the Oracle VPS serves `/var/www/underglow` with `deploy/nginx.conf`, reached through the
Cloudflare tunnel (proxied CNAME `underglow`). Reinstall the vhost only when that file changes.
