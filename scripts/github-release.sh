#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Makes the GitHub release for a version already on dl.hbx.sh: tag v<version> on the commit it was
# built from, with the same files, their ML-DSA-65 statements and signatures, SHA512SUMS and the
# desktop key, each checked before it is attached. Does nothing when the release exists.
#   sh scripts/github-release.sh <version> [commit]
# The commit defaults to downloads.json's when that names this version. Needs GH_TOKEN with
# contents: write (Build on main, or the Release workflow).
set -eu
version=${1:?version}
base=${DL_BASE:-https://dl.hbx.sh}
repo=${GITHUB_REPOSITORY:-hermitbox/desktop}
if gh release view "v$version" --repo "$repo" >/dev/null 2>&1; then
  echo "v$version already has its GitHub release"
  exit 0
fi
is_nightly=false
case "$version" in *-nightly.*) is_nightly=true ;; esac
commit=${2:-}
if [ -z "$commit" ]; then
  feed_name=downloads.json
  [ "$is_nightly" = true ] && feed_name=nightly.json
  commit=$(curl -fsSL "$base/desktop/$feed_name" | jq -r --arg v "$version" 'select(.version == $v) | .commit')
fi
[ -n "$commit" ] || { echo "No commit for $version: pass it, or publish it first" >&2; exit 1; }
root=$(pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
get() { curl -fsSL --retry 3 -o "$1" "$base/desktop/$version/$1"; }
get SHA512SUMS
get desktop-release.pem
files='SHA512SUMS desktop-release.pem'
for name in $(awk '{print $2}' SHA512SUMS); do
  get "$name"
  files="$files $name"
  if curl -fsS -o /dev/null -I "$base/desktop/$version/$name.statement"; then
    get "$name.statement"
    get "$name.statement.sig"
    files="$files $name.statement $name.statement.sig"
  fi
done
cmp desktop-release.pem "$root/keys/desktop-release.pem"
bun "$root/scripts/check-release-dir.ts" . "$version"
hermitbox=$(curl -fsSL "https://raw.githubusercontent.com/$repo/$commit/pins.json" | jq -r .hermitbox.version)
cat > notes.md <<NOTES
Hermitbox Desktop $version, with Hermitbox $hermitbox. The same files are on https://dl.hbx.sh.

- Linux: AppImage, .deb and .rpm (x86_64).
- macOS: .dmg for Apple silicon and for Intel, ad-hoc signed and not notarised by Apple: open it once with System Settings › Privacy & Security › Open Anyway.
- Windows: the installer, signed with a self-signed certificate Windows does not trust: SmartScreen shows More info › Run anyway once.

Each file's SHA-512 is in SHA512SUMS. Each also has an ML-DSA-65 statement (version, target, SHA-512) signed with desktop-release.pem. Check it with OpenSSL 3.5 or later:

\`\`\`sh
openssl pkeyutl -verify -pubin -inkey desktop-release.pem -rawin -in <file>.statement -sigfile <file>.statement.sig
\`\`\`
NOTES
latest_flag=""
release_title="Hermitbox Desktop $version"
if [ "$is_nightly" = true ]; then
  latest_flag="--prerelease --latest=false"
  release_title="Hermitbox Desktop $version (nightly)"
else
  current=$(curl -fsSL "$base/desktop/downloads.json" 2>/dev/null | jq -r '.version // empty' || true)
  if [ -n "$current" ] && [ "$(bun -e 'console.log(Bun.semver.order(process.argv[1], process.argv[2]))' "$version" "$current")" = "-1" ]; then
    latest_flag="--latest=false"
  fi
fi
# shellcheck disable=SC2086
gh release create "v$version" $files --repo "$repo" --target "$commit" $latest_flag \
  --title "$release_title" --notes-file notes.md
echo "released v$version on $commit"
