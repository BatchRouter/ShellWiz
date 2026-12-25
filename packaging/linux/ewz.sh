#!/bin/sh
# Packs the taskbar as one file for ExeWiz: ewz.sh <shellwiz binary> <output folder>
#
# Opening it starts ShellWiz on the current desktop. The login session needs
# the package from deb.sh.
set -eu
binary=$1 output=$2
here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../../Cargo.toml" | head -n 1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/linux-x64"
cp "$binary" "$work/linux-x64/shellwiz"
cp "$here/../../LICENSE" "$here/../../NOTICE" "$work/linux-x64/"
cat > "$work/recipe.json" <<RECIPE
{
  "id": "com.batchrouter.shellwiz",
  "name": "ShellWiz",
  "version": "$version",
  "mode": "run",
  "sources": [{ "target": "linux-x64", "root": "linux-x64", "entry": "shellwiz" }]
}
RECIPE
mkdir -p "$output"
ewiz pack "$work/recipe.json" --platform-specific --compression zipwiz --test \
    --output "$output/ShellWiz-linux-x64.ewz"
