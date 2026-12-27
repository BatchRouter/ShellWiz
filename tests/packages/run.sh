#!/bin/sh
# Installs, starts and removes every Linux package on a clean computer of its kind:
#   run.sh <folder with the packages> [output folder]
# Needs Docker. The pictures and logs are in the output folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
packages=$(realpath "$1") output=${2:-target/packages-tried}
mkdir -p "$output"
output=$(realpath "$output")
try() {
    name=$1 image=$2 file=$3
    mkdir -p "$output/$name"
    for again in 1 2 3; do
        timeout 120 docker pull --quiet "$image" && break
        [ $again != 3 ] || return 1
    done
    # With --init a signal reaches the script, so the time limit works.
    timeout --kill-after=10 300 docker run --rm --init --volume "$packages/$file:/try/$file:ro" \
        --volume "$here/inside.sh:/try/inside.sh:ro" --volume "$output/$name:/out" \
        "$image" sh /try/inside.sh "/try/$file"
}
# They mostly wait for downloads, so they run side by side.
jobs=
for kind in "ubuntu ubuntu:24.04 shellwiz-linux-x64.deb" "debian debian:13 shellwiz-linux-x64.deb" \
    "fedora fedora:latest shellwiz-linux-x64.rpm" "arch archlinux:latest shellwiz-linux-x64.pkg.tar.zst"; do
    set -- $kind
    (try "$@") > "$output/$1.txt" 2>&1 &
    jobs="$jobs $1:$!"
done
bad=0
for job in $jobs; do
    name=${job%:*}
    if wait "${job#*:}" && python3 "$here/looks.py" "$output/$name/window.xwd"; then
        echo "OK      $name"
        grep '^Note' "$output/$name.txt" || true
    else
        bad=1
        echo "NOT OK  $name"
        tail -n 60 "$output/$name.txt"
    fi
done
exit $bad
