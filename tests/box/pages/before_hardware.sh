# A made-up computer for the Hardware, Color profiles, Thunderbolt and Drawing
# tablet pages. Also a check that no real system service can be reached from here.
if [ -e /run/dbus/system_bus_socket ] || [ -e /var/run/dbus/system_bus_socket ] ||
    [[ $DBUS_SYSTEM_BUS_ADDRESS != unix:path=/tmp/* && $DBUS_SYSTEM_BUS_ADDRESS != unix:abstract=/tmp/* ]]; then
    echo "THE REAL SYSTEM BUS CAN BE REACHED. STOPPED."
    kill $(jobs -p) "$LABWC_PID" 2>/dev/null
    exit 1
fi
export SHELLWIZ_HW_ROOT=$T/hw
# put PATH TEXT: a made-up file of the kernel.
put() { mkdir -p "$(dirname "$T/hw/$1")"; printf '%b\n' "$2" >"$T/hw/$1"; }
# driven FOLDER NAME: the driver a part has.
driven() { mkdir -p "$T/hw/$1" "$T/hw/drivers/$2"; ln -sfn "$T/hw/drivers/$2" "$T/hw/$1/driver"; }
put usr/share/misc/pci.ids '2222  Acme Corporation\n\t0001  Chip [Graphics 9]\n\t0002  Radio 6E\n\t0003  Sound Controller'
put usr/share/misc/usb.ids '3333  Example Inc.\n\t0001  Mouse\n\t0002  Phone'
put proc/sys/kernel/hostname 'annas-pc'
put etc/passwd 'anna:x:1000:1000:Anna Persson,,,:/home/anna:/bin/sh'
put sys/class/dmi/id/sys_vendor 'Acme'
put sys/class/dmi/id/product_name 'Book 3'
put sys/class/dmi/id/product_serial 'PRODSERIAL99'
put proc/cpuinfo 'processor : 0\nmodel name : Example CPU @ 2 GHz\nprocessor : 1'
put proc/meminfo 'MemTotal:    8388608 kB'
put sys/class/drm/card0/device/vendor 0x2222
put sys/class/drm/card0/device/device 0x0001
driven sys/class/drm/card0/device acmegfx
put sys/class/drm/card0-eDP-1/status connected
put sys/class/drm/card0-eDP-1/modes '1920x1080'
put sys/class/drm/card0-HDMI-A-1/status connected
put sys/class/drm/card0-HDMI-A-1/modes '2560x1440'
python3 -I -c '
e=bytearray(128); e[1:7]=b"\xff"*6; e[8:10]=b"\x04\x6d"; e[12]=7
e[54:72]=bytes([0,0,0,0xfc,0])+b"View 27\n     "
open("'"$T"'/hw/sys/class/drm/card0-HDMI-A-1/edid","wb").write(e)'
put sys/block/nvme0n1/size 1000215216
put sys/block/nvme0n1/device/model 'Example SSD 512'
put sys/block/nvme0n1/device/serial 'DRIVESERIAL42'
driven sys/block/nvme0n1/device nvme
put sys/class/net/wlan0/device/vendor 0x2222
put sys/class/net/wlan0/device/device 0x0002
put sys/class/net/wlan0/address 'aa:bb:cc:dd:ee:ff'
mkdir -p "$T/hw/sys/class/net/wlan0/wireless"
driven sys/class/net/wlan0/device acmewifi
put sys/class/sound/card0/device/vendor 0x2222
put sys/class/sound/card0/device/device 0x0003
driven sys/class/sound/card0/device snd_acme
for n in 1 2 3; do put sys/bus/usb/devices/1-$n/idVendor 3333; put sys/bus/usb/devices/1-$n/serial "USBSERIAL$n"; done
put sys/bus/usb/devices/1-1/idProduct 0001
driven sys/bus/usb/devices/1-1/1-1:1.0 usbhid
put sys/bus/usb/devices/1-2/idProduct 0002
put sys/bus/usb/devices/1-3/idProduct 0009
put sys/bus/usb/devices/1-3/product "Anna's recorder on annas-pc"
put var/crash/_usr_bin_example-editor.1000.crash 'memory: SECRETWORDS'
mkdir -p "$T/bin-hardware"
cat >"$T/bin-hardware/coredumpctl" <<'END'
#!/bin/sh
echo '[{"time":1798000000000000,"exe":"/home/anna/bin/example-player","sig":11}]'
END
chmod +x "$T/bin-hardware/coredumpctl"
export PATH=$T/bin-hardware:$PATH
