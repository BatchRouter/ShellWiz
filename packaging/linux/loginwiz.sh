#!/bin/sh
# Gets the LoginWiz that belongs to this version, for its lock screen:
#   loginwiz.sh [folder]
# Build it there with cargo afterwards.
set -eu
revision=80eec3625ba1cd704d123c8e3be6b0e43e2507bf
folder=${1:-$(dirname "$0")/../../target/loginwiz}
[ "$(git -C "$folder" rev-parse --verify --quiet HEAD 2>/dev/null)" = "$revision" ] && [ -e "$folder/.git" ] && exit 0
mkdir -p "$folder"
git -C "$folder" init --quiet
git -C "$folder" fetch --quiet --depth 1 https://github.com/BatchRouter/LoginWiz.git "$revision"
git -C "$folder" checkout --quiet --detach FETCH_HEAD
