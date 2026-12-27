#!/bin/sh
# Makes the RPM and the Arch package from the DEB, so all three hold the same files:
#   others.sh <deb> <output folder>
set -eu
deb=$(realpath "$1") output=$2
mkdir -p "$output"
output=$(realpath "$output")
version=$(dpkg-deb --field "$deb" Version)
machine=$(uname -m)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root
dpkg-deb --extract "$deb" "$root"
chmod 755 "$root"
# Debian keeps the way to sign in under another name.
rule=etc/pam.d/wiz-lock
if [ -e "$root/$rule" ]; then
    sed -i 's/^@include common-auth$/auth include system-auth/' "$root/$rule"
    grep -qx 'auth include system-auth' "$root/$rule"
fi
summary='Taskbar, Start and desktop session from the Wiz family'
site=https://github.com/BatchRouter/ShellWiz

# A folder goes with the last package that names it, so all of them are named.
(cd "$root" && find . ! -type d -printf '/%P\n' | sed -E 's|^(/etc/.*)$|%config(noreplace) \1|'
    find ./usr/share -mindepth 1 -type d -printf '%%dir /%p\n' | sed 's|/\./|/|') > "$work/files"
cat > "$work/shellwiz.spec" <<SPEC
Name: shellwiz
Version: $version
Release: 1
Summary: $summary
License: See /usr/share/doc/shellwiz
URL: $site
Requires: libGL.so.1()(64bit), libEGL.so.1()(64bit), libX11.so.6()(64bit), libXcursor.so.1()(64bit)
Requires: libXi.so.6()(64bit), libxkbcommon.so.0()(64bit), libxkbcommon-x11.so.0()(64bit), xdg-utils
Recommends: muffin, cinnamon-session, cinnamon-settings-daemon, cinnamon-screensaver, NetworkManager
Recommends: pulseaudio-utils, tesseract, upower, xorg-x11-server-Xwayland
%description
ShellWiz adds a taskbar with Start, search, snap layouts, sound, network and
power controls. Run it next to an X11 desktop, or choose ShellWiz on the
login screen to use it as the whole desktop.
%install
cp -a "$root/." %{buildroot}/
%files -f $work/files
SPEC
rpmbuild -bb --quiet --target "$machine" --define "_topdir $work/rpm" --define "_rpmdir $work/out" \
    --define '_build_id_links none' --define '__strip /bin/true' --define 'debug_package %{nil}' \
    --define '_binary_payload w19.zstdio' "$work/shellwiz.spec"
mv "$work/out/$machine/"*.rpm "$output/shellwiz-linux-x64.rpm"

# Pacman wants its own files first.
{
    cat <<INFO
pkgname = shellwiz
pkgbase = shellwiz
pkgver = $version-1
pkgdesc = $summary
url = $site
builddate = $(date +%s)
packager = The ShellWiz authors
size = $(du -sb "$root" | cut -f1)
arch = $machine
license = custom
INFO
    for need in glibc gcc-libs libglvnd libinput libx11 libxcursor libxi libxkbcommon \
        libxkbcommon-x11 mesa pam seatd systemd-libs xdg-utils; do
        echo "depend = $need"
    done
    for more in 'muffin: window manager of the X11 session' 'cinnamon-session: X11 session' \
        'cinnamon-settings-daemon: X11 session' 'cinnamon-screensaver: lock screen of the X11 session' \
        'networkmanager: network page' 'libpulse: sound' 'tesseract: text in pictures' \
        'upower: battery' 'xorg-xwayland: X11 apps in the Wayland session'; do
        echo "optdepend = $more"
    done
    if [ -e "$root/$rule" ]; then echo "backup = $rule"; fi
} > "$root/.PKGINFO"
(cd "$root" && tar --owner=0 --group=0 --numeric-owner -cf - .PKGINFO $(ls)) |
    zstd -q -19 -T0 > "$output/shellwiz-linux-x64.pkg.tar.zst"
