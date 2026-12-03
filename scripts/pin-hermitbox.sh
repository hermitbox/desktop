#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Pins the app to a published hermitbox release: the digests of the release's install.sh and of its
# SHA256SUMS (which names the host bundles' and their signatures' digests) in pins.json, and
# the window's SDK to the release's own package (bun.lock records its integrity).
#   sh scripts/pin-hermitbox.sh 0.2.0
set -eu
version=${1:?version}
base="https://github.com/hermitbox/hermitbox/releases/download/v$version"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 -o "$tmp/install.sh" "$base/install.sh"
grep -q "__HERMITBOX_" "$tmp/install.sh" && { echo "install.sh of v$version still has placeholders" >&2; exit 1; }
sum=$(sha256sum "$tmp/install.sh" | cut -d' ' -f1)
curl -fsSL --retry 3 -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
for arch in x64 arm64; do
  grep -q " hermitbox-bundle-linux-$arch.tar.gz\$" "$tmp/SHA256SUMS" && grep -q " hermitbox-bundle-linux-$arch.tar.gz.sig\$" "$tmp/SHA256SUMS" ||
    { echo "SHA256SUMS of v$version names no linux-$arch bundle and signature" >&2; exit 1; }
done
sums=$(sha256sum "$tmp/SHA256SUMS" | cut -d' ' -f1)
jq --arg v "$version" --arg s "$sum" --arg m "$sums" --arg b "$base" \
  '.hermitbox.version = $v | .hermitbox.installer = ($b + "/install.sh") | .hermitbox.installerSha256 = $s | .hermitbox.sums = ($b + "/SHA256SUMS") | .hermitbox.sumsSha256 = $m | .hermitbox.sdk = ($b + "/hermitbox-" + $v + ".tgz")' \
  pins.json > "$tmp/pins.json"
mv "$tmp/pins.json" pins.json
(cd ui && bun remove hermitbox >/dev/null && bun add "hermitbox@$base/hermitbox-$version.tgz")
rm -rf ui/vendor
echo "pinned hermitbox $version: install.sh $sum, SHA256SUMS $sums"
