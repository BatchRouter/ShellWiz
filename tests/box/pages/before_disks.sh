# Made-up kernel lists for the Disks page, and a check that the real disk
# service cannot be reached from here.
if [ -e /run/dbus/system_bus_socket ] || [ -e /var/run/dbus/system_bus_socket ] ||
    [[ $DBUS_SYSTEM_BUS_ADDRESS != unix:path=/tmp/* && $DBUS_SYSTEM_BUS_ADDRESS != unix:abstract=/tmp/* ]]; then
    echo "THE REAL SYSTEM BUS CAN BE REACHED. STOPPED."
    kill $(jobs -p) "$LABWC_PID" 2>/dev/null
    exit 1
fi
export SHELLWIZ_DISK_ROOT=$T/diskroot
mkdir -p "$T/diskroot/proc/self" "$T/diskroot/proc/4242/fd"
printf '%s\n' \
    '20 1 253:1 / / rw - ext4 /dev/mapper/vg-root rw' \
    '21 20 259:2 / /boot rw - ext4 /dev/nvme0n1p2 rw' \
    '22 21 259:1 / /boot/efi rw - vfat /dev/nvme0n1p1 rw' \
    '23 20 8:17 / /media/user/HOLIDAY rw - exfat /dev/sdb1 rw' >"$T/diskroot/proc/self/mountinfo"
printf 'Filename Type Size Used Priority\n/dev/dm-2 partition 1 0 -2\n' >"$T/diskroot/proc/swaps"
for pair in dm-0/nvme0n1p3 dm-1/dm-0 dm-2/dm-0 dm-3/sdc1; do
    mkdir -p "$T/diskroot/sys/class/block/${pair%/*}/slaves"
    : >"$T/diskroot/sys/class/block/${pair%/*}/slaves/${pair#*/}"
done
# A program that has a file of the stick open.
ln -s /media/user/HOLIDAY "$T/diskroot/proc/4242/cwd"
echo xed >"$T/diskroot/proc/4242/comm"
printf '%s\t%s\t%s\n' \
    / 61000000000 234000000000 /boot 400000000 1700000000 /boot/efi 30000000 512000000 \
    /media/user/HOLIDAY 21000000000 31900000000 /media/user/Data 700000000000 2000000000000 \
    >"$T/diskroot/space"
