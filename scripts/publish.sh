#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Publishes one Build run's packages to dl.hbx.sh (infra/dl): each file under
# /desktop/builds/<commit>/, then SHA256SUMS and the self-test reports, then latest.json, which
# the download page reads. Runs only in the Build workflow on main, whose OIDC token for
# https://dl.hbx.sh is the one credential the Worker accepts.
#   sh scripts/publish.sh <dir with the packages>
set -eu
dir=${1:?directory}
base=${DL_BASE:-https://dl.hbx.sh}
commit=${GITHUB_SHA:?}
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' src-tauri/Cargo.toml | head -1)
part=$((64 * 1024 * 1024))
token() {
  curl -fsS -H "Authorization: bearer $ACTIONS_ID_TOKEN_REQUEST_TOKEN" "$ACTIONS_ID_TOKEN_REQUEST_URL&audience=https://dl.hbx.sh" | jq -r .value
}
put() { # file, name
  url="$base/desktop/builds/$commit/$2"
  size=$(wc -c < "$1")
  if [ "$size" -le "$part" ]; then
    curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" --data-binary "@$1" "$url"
    return
  fi
  upload=$(curl -fsS -X PUT -H "Authorization: Bearer $(token)" "$url?uploads" | jq -r .upload)
  parts=/tmp/parts.json; echo '[]' > "$parts"; n=1; offset=0
  while [ "$offset" -lt "$size" ]; do
    dd if="$1" bs=1048576 skip=$((offset / 1048576)) count=$((part / 1048576)) 2>/dev/null > /tmp/part
    answer=$(curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" --data-binary @/tmp/part "$url?upload=$upload&part=$n")
    jq --argjson p "$answer" '. + [$p]' "$parts" > "$parts.new" && mv "$parts.new" "$parts"
    n=$((n + 1)); offset=$((offset + part))
  done
  curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" -H 'content-type: application/json' --data-binary "@$parts" "$url?upload=$upload&complete"
}
classify() { # name -> os arch kind
  case $1 in
    *.AppImage) echo linux x86_64 AppImage ;;
    *.deb) echo linux x86_64 .deb ;;
    *.rpm) echo linux x86_64 .rpm ;;
    *aarch64.dmg) echo macos aarch64 .dmg ;;
    *x64.dmg) echo macos x86_64 .dmg ;;
    *setup.exe) echo windows x86_64 installer ;;
    *) echo '' ;;
  esac
}
cd "$dir"
files='[]'
: > SHA256SUMS
for f in *; do
  set -- $(classify "$f")
  [ $# -eq 3 ] || continue
  sum=$(sha256sum "$f" | cut -d' ' -f1)
  printf '%s  %s\n' "$sum" "$f" >> SHA256SUMS
  put "$f" "$f"
  files=$(printf '%s' "$files" | jq --arg n "$f" --arg o "$1" --arg a "$2" --arg k "$3" --arg s "$sum" --argjson z "$(wc -c < "$f")" \
    '. + [{name: $n, os: $o, arch: $a, kind: $k, sha256: $s, size: $z}]')
  echo "published $f"
done
put SHA256SUMS SHA256SUMS
tests='{}'
for r in self-test-*.json; do
  [ -f "$r" ] || continue
  put "$r" "$r"
  tests=$(printf '%s' "$tests" | jq --arg n "${r#self-test-}" --slurpfile v "$r" '. + {($n | rtrimstr(".json")): {ok: $v[0].ok, launchToShellMs: $v[0].launchToShellMs, totalMs: $v[0].totalMs}}')
done
jq -n --arg c "$commit" --arg v "$version" --arg t "$(date -u +%Y-%m-%dT%H:%M:%SZ)" --argjson f "$files" --argjson s "$tests" \
  '{commit: $c, version: $v, publishedAt: $t, files: $f, selfTests: $s}' > latest.json
curl -fsS --retry 3 -X PUT -H "Authorization: Bearer $(token)" -H 'content-type: application/json' --data-binary @latest.json "$base/desktop/latest.json"
cat latest.json
