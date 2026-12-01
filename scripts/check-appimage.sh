#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Checks that a built AppImage carries what the bundler downloaded while packaging, intact: its
# launcher (AppRun.wrapped) is an ELF executable and its start-up hooks are shell scripts. The
# bundler fetches these from GitHub and packs whatever answered, an error page included, so a
# broken download builds an AppImage that cannot start. Exits non-zero, naming the file, if not.
#   sh scripts/check-appimage.sh <file.AppImage>
set -eu
app=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cd "$dir"
"$app" --appimage-extract > /dev/null
bad=0
# ELF's magic number (the ELF specification): 0x7f 'E' 'L' 'F'.
if [ "$(head -c 4 squashfs-root/AppRun.wrapped | od -An -tx1 | tr -d ' \n')" != 7f454c46 ]; then
  echo "AppRun.wrapped in $1 is not an ELF executable: $(head -c 120 squashfs-root/AppRun.wrapped | tr '\n' ' ')" >&2
  bad=1
fi
for hook in squashfs-root/apprun-hooks/*; do
  [ -e "$hook" ] || continue
  if [ "$(head -c 2 "$hook")" != '#!' ] && [ "$(head -c 1 "$hook")" != '#' ]; then
    echo "${hook#squashfs-root/} in $1 is not a shell script: $(head -c 120 "$hook" | tr '\n' ' ')" >&2
    bad=1
  fi
done
[ "$bad" = 0 ] && echo "$1: launcher and start-up hooks intact"
exit "$bad"
