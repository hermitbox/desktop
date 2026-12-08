#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Publishes a version of Hermitbox Desktop to dl.hbx.sh (infra/dl): each package as
# /desktop/<version>/Hermitbox-<version>-<target>, then SHA512SUMS and the self-test reports, then
# /desktop/downloads.json in the shape hermitbox.dev's download page reads (id, url, bytes, sha512).
# A version is published once: when its SHA512SUMS is already there, this does nothing, so a new
# version (a pull request that raises src-tauri/Cargo.toml's) is what publishes. It runs only in
# the Build workflow on main, whose OIDC token for https://dl.hbx.sh is the one credential the
# Worker accepts.
#   sh scripts/publish.sh <dir with the packages>
set -eu
dir=${1:?directory}
base=${DL_BASE:-https://dl.hbx.sh}
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' src-tauri/Cargo.toml | head -1)
if curl -fsS -o /dev/null -I "$base/desktop/$version/SHA512SUMS"; then
  echo "Hermitbox Desktop $version is already on $base; raise the version to publish."
  exit 0
fi
part=$((64 * 1024 * 1024))
token() {
  curl -fsS -H "Authorization: bearer $ACTIONS_ID_TOKEN_REQUEST_TOKEN" "$ACTIONS_ID_TOKEN_REQUEST_URL&audience=https://dl.hbx.sh" | jq -r .value
}
put() { # file, name
  url="$base/desktop/$version/$2"
  size=$(wc -c < "$1")
  if [ "$size" -le "$part" ]; then
    curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" --data-binary "@$1" "$url"
    return
  fi
  upload=$(curl -fsS -X PUT -H "Authorization: Bearer $(token)" "$url?uploads" | jq -r .upload)
  parts=$(mktemp); echo '[]' > "$parts"; n=1; offset=0; chunk=$(mktemp)
  while [ "$offset" -lt "$size" ]; do
    dd if="$1" bs=1048576 skip=$((offset / 1048576)) count=$((part / 1048576)) 2>/dev/null > "$chunk"
    answer=$(curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" --data-binary "@$chunk" "$url?upload=$upload&part=$n")
    jq --argjson p "$answer" '. + [$p]' "$parts" > "$parts.new" && mv "$parts.new" "$parts"
    n=$((n + 1)); offset=$((offset + part))
  done
  curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" -H 'content-type: application/json' --data-binary "@$parts" "$url?upload=$upload&complete"
}
# Tauri's file name -> the page's id and our published name.
target() {
  case $1 in
    *.AppImage) echo "linux-x86_64-appimage Hermitbox-$version-x86_64.AppImage" ;;
    *.deb) echo "linux-x86_64-deb Hermitbox-$version-amd64.deb" ;;
    *.rpm) echo "linux-x86_64-rpm Hermitbox-$version-x86_64.rpm" ;;
    *aarch64.dmg) echo "macos-aarch64-dmg Hermitbox-$version-aarch64.dmg" ;;
    *x64.dmg) echo "macos-x86_64-dmg Hermitbox-$version-x86_64.dmg" ;;
    *setup.exe) echo "windows-x86_64-exe Hermitbox-$version-x86_64-setup.exe" ;;
  esac
}
root=$(pwd)
cd "$dir"
files='[]'
: > SHA512SUMS
seen=' '
# Only this version's packages (Tauri puts the version in every name; RPM converts `-` in pre-releases), and never two for one target.
base_ver=${version%%-*}
pre_ver=${version#*-}
for f in *; do
  set -- $(target "$f")
  [ $# -eq 2 ] || continue
  case $f in
    *"$version"*) ;;
    *.rpm)
      [ "$base_ver" != "$version" ] || { echo "skipping $f: not version $version"; continue; }
      case $f in *"$base_ver"*"$pre_ver"*) ;; *) echo "skipping $f: not version $version"; continue ;; esac
      ;;
    *) echo "skipping $f: not version $version"; continue ;;
  esac
  case $seen in *" $1 "*) echo "two packages for $1; refusing to publish" >&2; exit 1 ;; esac
  seen="$seen$1 "
  sum=$(sha512sum "$f" | cut -d' ' -f1)
  printf '%s  %s\n' "$sum" "$2" >> SHA512SUMS
  put "$f" "$2"
  entry=$(jq -n --arg id "$1" --arg u "$base/desktop/$version/$2" --arg s "$sum" --argjson b "$(wc -c < "$f")" \
    '{id: $id, url: $u, bytes: $b, sha512: $s}')
  # With the desktop's ML-DSA-65 key (the release environment's secret), each file gets a statement
  # (product, version, target, SHA-512) and its signature; without it, none, and the page says so.
  if [ -n "${DESKTOP_SIGNING_KEY:-}" ]; then
    printf 'hermitbox-desktop release\n%s\n%s\n%s\n' "$version" "$1" "$sum" > "$2.statement"
    bun "$root/scripts/sign-statement.ts" "$2.statement" "$2.statement.sig"
    put "$2.statement" "$2.statement"
    put "$2.statement.sig" "$2.statement.sig"
    entry=$(printf '%s' "$entry" | jq --arg st "$base/desktop/$version/$2.statement" '. + {statement: $st, signature: ($st + ".sig")}')
  fi
  files=$(printf '%s' "$files" | jq --argjson e "$entry" '. + [$e]')
  echo "published $2"
done
tests='{}'
for r in self-test-*.json; do
  [ -f "$r" ] || continue
  put "$r" "$r"
  tests=$(printf '%s' "$tests" | jq --arg n "${r#self-test-}" --slurpfile v "$r" \
    '. + {($n | rtrimstr(".json")): {ok: $v[0].ok, launchToShellMs: $v[0].launchToShellMs, totalMs: $v[0].totalMs}}')
done
channel=${DESKTOP_CHANNEL:-stable}
feed_name=downloads.json
if [ "$channel" = nightly ]; then
  feed_name=nightly.json
elif [ "$channel" != stable ]; then
  echo "Unsupported DESKTOP_CHANNEL: $channel" >&2
  exit 1
fi
feed_url="$base/desktop/$feed_name"
dl_tmp=$(mktemp)
dl_code=$(curl -sS --retry 3 -o "$dl_tmp" -w '%{http_code}' "$feed_url")
current=""
if [ "$dl_code" = 200 ]; then
  current=$(jq -r '.version // empty' "$dl_tmp")
elif [ "$dl_code" != 404 ]; then
  echo "failed to read current $feed_name (HTTP $dl_code); refusing to publish" >&2
  rm -f "$dl_tmp"
  exit 1
fi
rm -f "$dl_tmp"
replace_feed=1
if [ -n "$current" ] && [ "$(bun -e 'console.log(Bun.semver.order(process.argv[1], process.argv[2]))' "$version" "$current")" = "-1" ]; then
  replace_feed=0
fi
put SHA512SUMS SHA512SUMS
if [ -n "${RUNNER_TEMP:-}" ] && [ -n "${GITHUB_SHA:-}" ]; then
  printf '%s\n' "$GITHUB_SHA" > "$RUNNER_TEMP/published-commit"
fi
[ -f "$root/keys/desktop-release.pem" ] && put "$root/keys/desktop-release.pem" desktop-release.pem
jq -n --arg v "$version" --arg c "${GITHUB_SHA:-}" --arg t "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --argjson f "$files" --argjson s "$tests" \
  '{version: $v, commit: $c, publishedAt: $t, files: $f, selfTests: $s}' > "$feed_name"
if [ "$replace_feed" = 0 ]; then
  echo "Published version $current is newer than $version; keeping $feed_name."
  exit 0
fi
curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" -H 'content-type: application/json' --data-binary "@$feed_name" "$feed_url"
cat "$feed_name"
