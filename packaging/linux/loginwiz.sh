#!/bin/sh
# Gets the LoginWiz that belongs to this version, for its lock and sign-in screens:
#   loginwiz.sh [folder]
# Build it there with cargo afterwards.
set -eu
revision=f04d43374b44f052470c485ae8802a777e3c45c9
folder=${1:-$(dirname "$0")/../../target/loginwiz}
[ "$(git -C "$folder" rev-parse --verify --quiet HEAD 2>/dev/null)" = "$revision" ] && [ -e "$folder/.git" ] && exit 0
mkdir -p "$folder"
git -C "$folder" init --quiet
git -C "$folder" fetch --quiet --depth 1 https://github.com/BatchRouter/LoginWiz.git "$revision"
git -C "$folder" checkout --quiet --detach FETCH_HEAD
