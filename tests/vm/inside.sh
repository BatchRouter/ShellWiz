#!/bin/bash
# Runs in the small computer, as its only session.
exec >/tmp/out/out.txt 2>&1
export PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin HOME=/tmp/home LANG=C.UTF-8
for word in $(cat /proc/cmdline); do
    case $word in
        wiz.case=*) name=${word#*=} ;;
        wiz.root=*) root=${word#*=} ;;
        wiz.libraries=*) libraries=${word#*=} ;;
    esac
done
mkdir -p "$HOME" /dev/pts /dev/shm /run/user/0
mount -t devpts devpts /dev/pts
mount -t tmpfs shm /dev/shm
chmod 700 /run/user/0
/usr/lib/systemd/systemd-udevd --daemon
udevadm trigger --type=subsystems --action=add
udevadm trigger --type=devices --action=add
udevadm settle --timeout=60
export XDG_RUNTIME_DIR=/run/user/0 LIBSEAT_BACKEND=builtin
[ -n "$libraries" ] && export LD_LIBRARY_PATH=$libraries
ls -l /dev/dri
for device in /dev/input/event*; do
    echo "$device $(udevadm info -q property "$device" | grep -E "^ID_INPUT|^ID_SEAT" | tr '\n' ' ')"
done
T=/tmp/out
windows=$root/window-manager/target/debug/wiz-windows
# ready WORD: the other side may take the next picture.
ready() { echo "$1" >>"$T/ready.txt"; }
rm -f "$T/ready.txt"
source "$root/tests/vm/case_$name.sh"
echo "--- end"
sync
echo o >/proc/sysrq-trigger
sleep 5
