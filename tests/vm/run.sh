#!/bin/bash
# Starts our window manager on a computer inside of the computer, with its own
# screen, keyboard and mouse. This tests what a window on the desktop cannot:
# the graphics card, the input devices and the start of a session.
#
#   tests/vm/run.sh <case> [seconds]
#
# The system of this computer is used, but nothing in it can be changed: every
# change goes into the memory of the small computer and is gone at the end.
set -u
here=$(dirname "$(readlink -f "$0")")
root=$(dirname "$(dirname "$here")")
name=${1:?which case, for example screen}
limit=${2:-300}
[ -f "$here/case_$name.sh" ] || { echo "There is no case $name." >&2; exit 1; }
for tool in qemu-system-x86_64 busybox cpio zstd python3; do
    command -v $tool >/dev/null || { echo "$tool is missing." >&2; exit 1; }
done
kernel=${KERNEL:-}
for file in $(ls -r /boot/vmlinuz-*); do
    [ -n "$kernel" ] && break
    [ -r "$file" ] && [ -d "/lib/modules/${file#*vmlinuz-}" ] && kernel=$file
done
[ -n "$kernel" ] || { echo "No kernel in /boot can be read." >&2; exit 1; }
modules=/lib/modules/${kernel#*vmlinuz-}

out=${VM_OUT:-$root/target/vm}/$name
mkdir -p "$out"
out=$(readlink -f "$out")
rm -f "$out"/*.png "$out"/*.txt "$out"/*.ppm "$out"/typed-*
start=$(mktemp -d)
trap 'rm -rf "$start"' EXIT
mkdir -p "$start"/{bin,proc,sys,dev,host,ram,new,modules}
cp "$(command -v busybox)" "$start/bin/busybox"
# A case that begins with "# screen: <module>" gets the card of that module
# instead of the virtual screen, and no pictures can be taken of it.
screen=$(sed -n '1s/^# screen: //p' "$here/case_$name.sh")
video=(-vga none)
[ -n "$screen" ] || video=(-device "virtio-vga,xres=${WIDTH:-1280},yres=${HEIGHT:-800}")
# What a module needs comes before it.
order=$(for module in 9p 9pnet_virtio overlay "${screen:-virtio-gpu}" virtio_input psmouse; do
    modprobe -D -S "${kernel#*vmlinuz-}" "$module" 2>/dev/null
done | sed -n 's/^insmod \([^ ]*\).*/\1/p' | awk '!seen[$0]++')
number=100
for file in $order; do
    number=$((number + 1))
    base=$(basename "$file")
    case $file in
        *.zst) zstd -qdc "$file" >"$start/modules/$number-${base%.zst}" ;;
        *.xz) xz -dc "$file" >"$start/modules/$number-${base%.xz}" ;;
        *) cp "$file" "$start/modules/$number-$base" ;;
    esac
done
cp "$here/init" "$start/init"
chmod +x "$start/init"
(cd "$start" && find . | cpio -o -H newc --quiet) >"$out/start.cpio"

speed="-accel tcg,thread=multi"
[ -w /dev/kvm ] && speed="-accel kvm -cpu host"
# shellcheck disable=SC2086
timeout "$limit" nice qemu-system-x86_64 $speed -m "${MEMORY:-1400}" -smp 2 \
    -kernel "$kernel" -initrd "$out/start.cpio" \
    -append "console=ttyS0 quiet panic=-1 wiz.case=$name wiz.root=$root wiz.libraries=${LIBRARIES:-}" \
    -virtfs "local,path=/,mount_tag=host,security_model=none,readonly=on,multidevs=remap" \
    -virtfs "local,path=$out,mount_tag=out,security_model=none" \
    "${video[@]}" \
    -device virtio-keyboard-pci -device virtio-mouse-pci -nic none -display none \
    -serial "file:$out/kernel.txt" -no-reboot \
    -qmp "unix:$out/control,server=on,wait=off" &
machine=$!
python3 -I "$here/control.py" "$out" "$here/case_$name.steps"
wait $machine
echo "Pictures and logs: $out"
