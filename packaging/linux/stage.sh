#!/bin/sh
# Lays out the installed files: stage.sh <shellwiz binary> <folder>
set -eu
binary=$1 root=$2
here=$(cd "$(dirname "$0")" && pwd)
share=$root/usr/share
install -Dm755 "$binary" "$root/usr/bin/shellwiz"
for entry in shellwiz shellwiz-files shellwiz-panel shellwiz-windows; do
    install -Dm644 "$here/$entry.desktop" "$share/applications/$entry.desktop"
done
install -Dm644 "$here/shellwiz-xsession.desktop" "$share/xsessions/shellwiz.desktop"
install -Dm644 "$here/shellwiz.session" "$share/cinnamon-session/sessions/shellwiz.session"
for icon in shellwiz shellwiz-files; do
    install -Dm644 "$here/$icon.png" "$share/icons/hicolor/256x256/apps/$icon.png"
done
for text in LICENSE NOTICE; do
    install -Dm644 "$here/../../$text" "$share/doc/shellwiz/$text"
done
