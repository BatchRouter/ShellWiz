#!/bin/sh
# Builds a Debian package:
#   deb.sh <shellwiz binary> <output folder> [wiz-windows binary] [LoginWiz folder]
#
# The X11 session uses the window manager, session manager and settings
# services of the Cinnamon project, which Debian, Ubuntu and Mint all carry.
# The Wayland session uses wiz-windows and is only there when it is given. Its
# lock screen is wiz-lock from LoginWiz, which stays off until the person turns
# it on. Get the right LoginWiz with loginwiz.sh and build it first.
set -eu
binary=$1 output=$2 windows=${3:-} login=${4:-}
here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/../../Cargo.toml" | head -n 1)
architecture=$(dpkg --print-architecture)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
chmod 755 "$root"
"$here/stage.sh" "$binary" "$root" "$windows" "$login"
needs= wants=
if [ -n "$login" ]; then
    needs=", libpam0g"
    # A change of the rules by an administrator survives an update.
    mkdir "$root/DEBIAN"
    echo /etc/pam.d/wiz-lock > "$root/DEBIAN/conffiles"
fi
if [ -n "$windows" ]; then
    needs="$needs, libseat1, libinput10, libgbm1, libudev1" wants=", xwayland"
fi
mkdir -p "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<CONTROL
Package: shellwiz
Version: $version
Architecture: $architecture
Maintainer: The ShellWiz authors <noreply@github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Section: x11
Priority: optional
Homepage: https://github.com/BatchRouter/ShellWiz
Depends: libc6 (>= 2.39), libgl1, libegl1, libx11-6, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, xdg-utils$needs
Recommends: muffin, cinnamon-session, cinnamon-settings-daemon, cinnamon-screensaver, policykit-1-gnome, network-manager, pulseaudio-utils, tesseract-ocr, upower$wants
Description: Taskbar, Start and desktop session from the Wiz family
 ShellWiz adds a taskbar with Start, search, snap layouts, sound, network and
 power controls. Run it next to an X11 desktop, or choose ShellWiz on the
 login screen to use it as the whole desktop.
CONTROL
mkdir -p "$output"
dpkg-deb --root-owner-group --build "$root" "$output/shellwiz_${version}_$architecture.deb"
