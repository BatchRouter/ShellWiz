#!/bin/sh
# Lays out the installed files:
#   stage.sh <shellwiz binary> <folder> [wiz-windows binary] [LoginWiz folder]
set -eu
binary=$1 root=$2 windows=${3:-} login=${4:-}
here=$(cd "$(dirname "$0")" && pwd)
share=$root/usr/share
install -Dm755 "$binary" "$root/usr/bin/shellwiz"
for entry in shellwiz shellwiz-files shellwiz-panel shellwiz-windows; do
    install -Dm644 "$here/$entry.desktop" "$share/applications/$entry.desktop"
done
install -Dm644 "$here/shellwiz-xsession.desktop" "$share/xsessions/shellwiz.desktop"
if [ -n "$windows" ]; then
    install -Dm755 "$windows" "$root/usr/bin/wiz-windows"
    install -Dm644 "$here/shellwiz-wayland.desktop" "$share/wayland-sessions/shellwiz.desktop"
fi
if [ -n "$login" ]; then
    install -Dm755 "$login/target/release/wiz-lock" "$root/usr/bin/wiz-lock"
    install -Dm644 "$login/packaging/linux/wiz-lock.pam" "$root/etc/pam.d/wiz-lock"
fi
install -Dm644 "$here/shellwiz.session" "$share/cinnamon-session/sessions/shellwiz.session"
for icon in shellwiz shellwiz-files; do
    install -Dm644 "$here/$icon.png" "$share/icons/hicolor/256x256/apps/$icon.png"
done
for text in LICENSE NOTICE; do
    install -Dm644 "$here/../../$text" "$share/doc/shellwiz/$text"
done
