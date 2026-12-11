#!/usr/bin/env bash
# Publishes a new version: builds a signed installer, makes the GitHub release that installed apps
# offer as an update, and points the website's download at it.
#
#   scripts/release.sh <version> <notes-file>     example: scripts/release.sh 0.3.0 /tmp/notes.txt
#
# Needs the private signing key (never in git). Lose it and installed apps cannot be updated any more.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

version="${1:-}"
notes="${2:-}"
key="${UNDERGLOW_UPDATER_KEY:-$HOME/.config/assistant/underglow-updater.key}"
repo=Fayberr/underglow
die() { echo "release: $*" >&2; exit 1; }

[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "give the version as 1.2.3"
[[ -s "$notes" ]] || die "give a file with the release notes (the app shows them in its update prompt)"
[[ -s "$key" ]] || die "signing key not found at $key"
[[ -z "$(git status --porcelain)" ]] || die "commit or stash your changes first"
gh release view "v$version" -R "$repo" >/dev/null 2>&1 && die "v$version already exists"

python3 - "$version" <<'PY'
import re, sys
v = sys.argv[1]
def put(path, pattern, repl, count=1):
    s = open(path).read()
    s, n = re.subn(pattern, repl, s, count=count, flags=re.M)
    assert n == count, (path, pattern, n)
    open(path, "w").write(s)
put("src-tauri/tauri.conf.json", r'^(  "version": )"[^"]+"', rf'\g<1>"{v}"')
put("src-tauri/Cargo.toml", r'^version = "[^"]+"', f'version = "{v}"')
put("package.json", r'^(  "version": )"[^"]+"', rf'\g<1>"{v}"')
put("package-lock.json", r'("name": "underglow",\n\s+"version": )"[^"]+"', rf'\g<1>"{v}"', 2)
PY

export PATH="$HOME/.cargo/bin:$HOME/.local/bin:/usr/lib/llvm-18/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/tmp/underglow-build/target}"
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-/tmp/underglow-build/xwin-cache}" XWIN_ARCH=x86_64
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}" CARGO_INCREMENTAL=0
out="$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/bundle/nsis"
exe="Underglow_${version}_x64-setup.exe"
rm -f "$out/$exe" "$out/$exe.sig"
TAURI_SIGNING_PRIVATE_KEY="$(cat "$key")" TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" \
  npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc --ci --config src-tauri/tauri.release.conf.json
[[ -s "$out/$exe" && -s "$out/$exe.sig" ]] || die "the build did not produce a signed installer"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cp "$out/$exe" "$out/$exe.sig" "$work/"
(cd "$work" && sha256sum "$exe" > SHA256SUMS)
# What installed apps read to find the update.
python3 - "$version" "$notes" "$work/$exe.sig" "https://github.com/$repo/releases/download/v$version/$exe" > "$work/latest.json" <<'PY'
import datetime, json, sys
version, notes, sig, url = sys.argv[1:5]
print(json.dumps({
    "version": version,
    "notes": open(notes).read().strip(),
    "pub_date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "platforms": {"windows-x86_64": {"signature": open(sig).read().strip(), "url": url}},
}, indent=2))
PY

git add -A src-tauri/tauri.conf.json src-tauri/Cargo.toml Cargo.lock package.json package-lock.json
git diff --cached --quiet || git -c user.email=contact@fayber.dev commit -q -m "Release $version"
git push -q
gh release create "v$version" -R "$repo" --target "$(git rev-parse HEAD)" --title "Underglow $version" --notes-file "$notes" \
  "$work/$exe" "$work/$exe.sig" "$work/latest.json" "$work/SHA256SUMS"

# The website: download links, the version and size under them, and the machine-readable facts.
size="$(python3 -c 'import os,sys; print(f"{os.path.getsize(sys.argv[1]) / 1048576:.1f}")' "$work/$exe")"
python3 - "$version" "$size" <<'PY'
import re, sys
v, size = sys.argv[1:3]
for path in ("site/index.html", "site/public/llms.txt"):
    s = open(path).read()
    s = re.sub(r"releases/download/v[\d.]+/Underglow_[\d.]+_x64-setup\.exe", f"releases/download/v{v}/Underglow_{v}_x64-setup.exe", s)
    s = re.sub(r"Version [\d.]+, [\d.]+ MB", f"Version {v}, {size} MB", s)
    s = re.sub(r'("softwareVersion": )"[\d.]+"', rf'\g<1>"{v}"', s)
    s = re.sub(r"Version \d+\.\d+\.\d+\. Every", f"Version {v}. Every", s)
    s = re.sub(r"Early version \d+\.\d+\.\d+", f"Early version {v}", s)
    open(path, "w").write(s)
PY
# The release notes go on top of the website's patch notes too.
python3 site/scripts/patchnotes.py add "$version" "$notes"
site/scripts/publish.sh
git add site/index.html site/public/llms.txt site/patchnotes.json
git diff --cached --quiet || git -c user.email=contact@fayber.dev commit -q -m "Website: download $version"
git push -q
echo "released v$version"
