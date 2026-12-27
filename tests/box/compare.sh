#!/bin/bash
# Runs cases with two programs and fails when a picture differs.
#
#   tests/box/compare.sh <old program> <new program> <case>...
#
# The pictures are in target/box/old and target/box/new, the differences in
# target/box/difference. Areas that may change are in ignore.txt.
set -u
box=$(dirname "$(readlink -f "$0")")
root=$(dirname "$(dirname "$box")")
old=$(readlink -f "${1:?the old program}")
new=$(readlink -f "${2:?the new program}")
shift 2
out=${BOX_OUT:-$root/target/box}
screen=${SCREEN_FROM:-61}
bad=0
for name in "$@"; do
    SHELLWIZ=$old BOX_OUT=$out/old "$box/run.sh" "$name" "$screen" >/dev/null &
    SHELLWIZ=$new BOX_OUT=$out/new "$box/run.sh" "$name" $((screen + 1)) >/dev/null
    wait
    echo "$name:"
    "$box/compare.py" "$out/old/$name" "$out/new/$name" \
        --ignore "$box/ignore.txt" --out "$out/difference" || bad=1
done
exit $bad
