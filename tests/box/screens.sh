#!/bin/bash
# The checks of the screens, as they run on every change. Takes a few minutes.
#
#   tests/box/screens.sh [first of two display numbers]
#
# No picture is compared with a stored one, because fonts and drawing differ
# between computers. Everything is in target/box/screens.
set -u
box=$(dirname "$(readlink -f "$0")")
root=$(dirname "$(dirname "$box")")
display=${1:-41}
out=${BOX_OUT:-$root/target/box/screens}
rm -rf "$out"
mkdir -p "$out"

# check NAME CASE DISPLAY SECONDS [LOOK]
check() {
    BOX_OUT=$out/$1 LOOK=${5:-} LIMIT=$4 "$box/run.sh" "$2" "$3" >"$out/$1.txt" 2>&1
}
check bars ci_bars "$display" 150 &
check panels ci_panels $((display + 1)) 150
wait $!
check dark ci_pages "$display" 300 &
check light ci_pages $((display + 1)) 300 light
wait $!
check motion smooth "$display" 100

failed=
# judge NAME: the lines of a check, and whether it finished without a fault.
judge() {
    echo "== $1"
    cat "$out/$1.txt"
    if grep -qE '^WRONG|^NOT OK|^THE |panicked' "$out/$1.txt"; then
        failed="$failed $1"
    elif ! grep -q '^DONE ' "$out/$1.txt"; then
        echo "WRONG: the check '$1' did not reach its end"
        failed="$failed $1"
    fi
}
for name in bars panels dark light; do judge "$name"; done
# Only one line of this case holds on every computer.
echo "== motion"
cat "$out/motion.txt"
grep -q '^OK    nothing moves at the end' "$out/motion.txt" || {
    echo "WRONG: something still moves when nobody touches anything"
    failed="$failed motion"
}
python3 -I "$box/screens.py" sheet "$out/pages.png" "$out/dark/ci_pages" "$out/light/ci_pages"
[ -z "$failed" ] || {
    echo
    echo "Failed:$failed"
    cat "$out"/*.txt | grep -E '^WRONG|^NOT OK|^THE |panicked' | sed 's/^/::error::/'
    exit 1
}
echo "All screens are right."
