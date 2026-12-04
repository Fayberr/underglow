#!/usr/bin/env bash
# Builds the site for https://underglow.fayber.dev and syncs it into the nginx root on this machine.
#
#   scripts/publish.sh [root]     default: /var/www/underglow (owned by the deploying user)
#
# Stops before touching the live root if the typecheck or the build fails.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
root="${1:-/var/www/underglow}"
cd "$here"

SITE_BASE=/ npm run build

if [[ ! -f dist/index.html || ! -f dist/404.html ]]; then
  echo "dist/ is incomplete, not publishing" >&2
  exit 1
fi

# Changed files move into place at the end and old ones go last, so a visitor mid-deploy never gets
# new HTML that points at assets not copied yet.
rsync -a --delete-after --delay-updates dist/ "$root/"
echo "published to $root"
