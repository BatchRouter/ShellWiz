#!/bin/bash
# Makes the pictures of docs/help anew.
#
#   tests/box/help.sh [display number]
#
# Build the program and the window manager first:
#   cargo build
#   cargo build --manifest-path window-manager/Cargo.toml --target-dir window-manager/target
set -eu
box=$(dirname "$(readlink -f "$0")")
root=$(dirname "$(dirname "$box")")
out=${BOX_OUT:-$root/target/box}
rm -rf "$out/help/help" "$out/help_session/help"
LIMIT=${LIMIT:-200} "$box/run.sh" help "${1:-41}"
LIMIT=${LIMIT:-200} "$box/run.sh" help_session "${1:-41}"
pictures=$root/docs/help/pictures
mkdir -p "$pictures"
# Every picture that a page names has to be among the new ones.
for name in $(grep -oh 'pictures/[a-z-]*\.png' "$root"/docs/help/*.md | sort -u); do
    name=${name#pictures/}
    if [ -f "$out/help/help/$name" ]; then
        cp "$out/help/help/$name" "$pictures/$name"
    else
        cp "$out/help_session/help/$name" "$pictures/$name"
    fi
done
