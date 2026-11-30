#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Updates Hermitbox.Hermitbox in microsoft/winget-pkgs for a version already published and checked
# on dl.hbx.sh, using Komac at a pinned version and SHA-256. Does nothing when WINGET_GITHUB_TOKEN
# is unset, when the version is already in winget-pkgs, or when an open pull request for it exists.
#   sh scripts/winget-update.sh <version>
set -eu

version=${1:?version}
base=${DL_BASE:-https://dl.hbx.sh}
repo=${GITHUB_REPOSITORY:-hermitbox/desktop}
winget_repo=${WINGET_REPO:-microsoft/winget-pkgs}
api_base=${GITHUB_API_URL:-https://api.github.com}
pkg_id=${WINGET_PACKAGE_ID:-Hermitbox.Hermitbox}
token=${WINGET_GITHUB_TOKEN:-}

KOMAC_VERSION=2.17.2
KOMAC_URL=${KOMAC_URL:-"https://github.com/russellbanks/Komac/releases/download/v${KOMAC_VERSION}/komac-${KOMAC_VERSION}-x86_64-unknown-linux-gnu.tar.gz"}
KOMAC_SHA256=b03b020eec98acfb0b53e284a6e21815b884be33de6785b97e7a120f0e748966

downloads=$(curl -fsSL --retry 3 "$base/desktop/downloads.json")
published=$(printf '%s' "$downloads" | jq -r '.version // empty')
if [ "$published" != "$version" ]; then
  echo "downloads.json names version '${published:-none}', not '$version'; refusing to update winget" >&2
  exit 1
fi

url=$(printf '%s' "$downloads" | jq -r '.files[] | select(.id == "windows-x86_64-exe") | .url' | head -1)
if [ -z "$url" ]; then
  echo "downloads.json has no windows-x86_64-exe entry for $version" >&2
  exit 1
fi
case "$url" in
  "$base/desktop/$version/"*.exe) ;;
  *)
    echo "refusing non-versioned or off-origin installer URL: $url" >&2
    exit 1
    ;;
esac

if [ -z "$token" ]; then
  echo "WINGET_GITHUB_TOKEN is not set; skipping winget manifest update for $version"
  exit 0
fi

# Package path in winget-pkgs: manifests/<first-letter-lower>/<Segment1>/<Segment2>
first=$(printf '%s' "$pkg_id" | cut -c1 | tr '[:upper:]' '[:lower:]')
pkg_path="manifests/$first/$(printf '%s' "$pkg_id" | tr '.' '/')"

api_status() {
  curl -sS -o /dev/null -w '%{http_code}' \
    -H "Authorization: Bearer $token" \
    -H 'Accept: application/vnd.github+json' \
    -H 'X-GitHub-Api-Version: 2022-11-28' \
    "$1"
}

ver_status=$(api_status "$api_base/repos/$winget_repo/contents/$pkg_path/$version")
if [ "$ver_status" = '200' ]; then
  echo "$pkg_id $version is already in $winget_repo"
  exit 0
fi
if [ "$ver_status" != '404' ]; then
  echo "checking $winget_repo/$pkg_path/$version returned HTTP $ver_status" >&2
  exit 1
fi

pkg_status=$(api_status "$api_base/repos/$winget_repo/contents/$pkg_path")
if [ "$pkg_status" = '404' ]; then
  echo "::warning::$pkg_id is not yet in $winget_repo; submit the initial manifest before automating updates"
  exit 0
fi
if [ "$pkg_status" != '200' ]; then
  echo "checking $winget_repo/$pkg_path returned HTTP $pkg_status" >&2
  exit 1
fi

open_prs=$(curl -fsS --get \
  -H "Authorization: Bearer $token" \
  -H 'Accept: application/vnd.github+json' \
  -H 'X-GitHub-Api-Version: 2022-11-28' \
  --data-urlencode "q=repo:$winget_repo is:pr is:open \"$pkg_id\" \"$version\" in:title" \
  "$api_base/search/issues" | jq -r --arg id "$pkg_id" --arg v "$version" '
    [.items[]?.title
     | select(contains($id))
     | select(endswith(" " + $v) or contains(" " + $v + " "))]
    | length')
if [ "$open_prs" -gt 0 ]; then
  echo "an open pull request already exists in $winget_repo for $pkg_id $version"
  exit 0
fi

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

curl -fsSL --retry 3 -o "$dir/komac.tar.gz" "$KOMAC_URL"
printf '%s  %s\n' "$KOMAC_SHA256" "$dir/komac.tar.gz" | sha256sum -c -
tar -xzf "$dir/komac.tar.gz" -C "$dir" komac

notes_url="https://github.com/$repo/releases/tag/v$version"
set -- update "$pkg_id" --version "$version" --urls "${url}|x64" --submit
if [ "$(api_status "$api_base/repos/$repo/releases/tags/v$version")" = '200' ]; then
  set -- "$@" --release-notes-url "$notes_url"
fi

# Tauri's NSIS stub has a 32-bit PE header, so |x64 tells Komac the installed binary's architecture.
GITHUB_TOKEN="$token" KOMAC_REPOSITORY="$winget_repo" KOMAC_NO_UPDATE_NOTIFIER=1 "$dir/komac" "$@"
