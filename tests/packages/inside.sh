#!/bin/sh
# Runs inside the clean computer of run.sh.
set -eu
file=$1
fail() { echo "NOT OK: $*"; exit 1; }
if command -v apt-get >/dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    # The small images leave out the documents, which belong to the package too.
    rm -f /etc/dpkg/dpkg.cfg.d/excludes /etc/dpkg/dpkg.cfg.d/docker
    apt-get -qq update
    tools() { apt-get -qq install --no-install-recommends xvfb x11-utils x11-apps libgl1-mesa-dri; }
    install() { apt-get -qq install --no-install-recommends "$file"; }
    remove() { apt-get -qq purge shellwiz; }
    listed() { dpkg -L shellwiz; }
    owned() { dpkg -S "$1"; }
elif command -v dnf >/dev/null; then
    flags='-y -q --setopt=install_weak_deps=False --setopt=tsflags='
    tools() { dnf $flags install xorg-x11-server-Xvfb xwininfo xwd mesa-dri-drivers util-linux findutils; }
    install() { dnf $flags --nogpgcheck install "$file"; }
    remove() { rpm -e shellwiz; }
    listed() { rpm -ql shellwiz; }
    owned() { rpm -qf "$1"; }
else
    sed -i '/^NoExtract/d' /etc/pacman.conf
    tools() { pacman -Syu --noconfirm --needed xorg-server-xvfb xorg-xwininfo xorg-xwd mesa; }
    install() { pacman -U --noconfirm "$file"; }
    remove() { pacman -Rn --noconfirm shellwiz; }
    listed() { pacman -Qlq shellwiz | sed 's|/$||'; }
    owned() { pacman -Qo "$1"; }
fi
tools
every() { find / -xdev \( -path /proc -o -path /sys -o -path /dev -o -path /tmp -o -path /try -o -path /out \) -prune -o -print | LC_ALL=C sort; }
every > /tmp/before
install
# With the folders above each file, which an RPM does not have to name.
listed | grep '^/[^.]' | while read -r path; do
    while [ "$path" != / ]; do echo "$path"; path=$(dirname "$path"); done
done | LC_ALL=C sort -u > /tmp/listed
grep -qx /usr/bin/shellwiz /tmp/listed || fail "the program is not in the package"
while read -r path; do [ -e "$path" ] || fail "$path is not there"; done < /tmp/listed
for program in shellwiz wiz-windows wiz-lock; do
    [ -x "/usr/bin/$program" ] || fail "$program is missing"
    ! ldd "/usr/bin/$program" | grep 'not found' || fail "$program misses a library"
done
rule=$(sed -nE 's/^(@include|auth include) +//p' /etc/pam.d/wiz-lock)
[ -e "/etc/pam.d/$rule" ] || fail "the lock screen has no way to sign in: $rule"

useradd --create-home person
Xvfb :7 -screen 0 1280x800x24 >/tmp/xvfb.txt 2>&1 &
export DISPLAY=:7 LIBGL_ALWAYS_SOFTWARE=1
for i in $(seq 50); do xwininfo -root >/dev/null 2>&1 && break; sleep 0.2; done
runuser -u person -- env HOME=/home/person XDG_RUNTIME_DIR=/tmp/run sh -c \
    'mkdir -m 700 /tmp/run; exec shellwiz --preview' >/out/log.txt 2>&1 &
program=$!
seen=
for i in $(seq 60); do
    kill -0 $program 2>/dev/null || { tail -n 30 /out/log.txt; fail "it ended by itself"; }
    xwininfo -root -tree 2>/dev/null | grep -i 'shellwiz' && { seen=1; break; }
    sleep 0.5
done
[ "$seen" ] || { xwininfo -root -tree; tail -n 30 /out/log.txt; fail "no window came"; }
sleep 4
kill -0 $program || fail "it ended after the start"
xwd -root -silent -out /out/window.xwd
# The program starts more of its kind, and not every image has pkill.
for signal in TERM KILL; do
    for folder in /proc/[0-9]*; do
        [ "$(stat -c %U "$folder" 2>/dev/null)" != person ] || kill -s $signal "${folder#/proc/}" 2>/dev/null || true
    done
    sleep 1
done
echo "It is closed."
chmod -R a+rwX /out

remove
userdel --remove person 2>/dev/null || fail "something of the program still runs"
left=
while read -r path; do
    if [ -e "$path" ] && ! grep -qxF "$path" /tmp/before && ! owned "$path" >/dev/null 2>&1; then left="$left $path"; fi
done < /tmp/listed
# Also what the program could have written outside its own files.
every > /tmp/after
more=$(LC_ALL=C comm -13 /tmp/before /tmp/after | grep -i 'wiz' | grep -v '^/var/\(cache\|log\)/' || true)
[ -z "$left$more" ] || fail "left behind:$left $more"
echo "Note: $(. /etc/os-release; echo "$PRETTY_NAME"), $(wc -l < /tmp/listed) files and folders came and went"
