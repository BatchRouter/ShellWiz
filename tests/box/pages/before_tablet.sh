source "$T/before_hardware.sh"
put proc/bus/input/devices 'I: Bus=0003 Vendor=056a Product=0357 Version=0100\nN: Name="Acme Draw M Pen"\nB: KEY=1c03 0 0 0 0 0\n\nI: Bus=0003 Vendor=056a Product=0357 Version=0100\nN: Name="Acme Draw M Pad"\nB: KEY=f 0 0 0 0'
cp "$T/hw/sys/class/drm/card0-HDMI-A-1/edid" "$T/hw/sys/class/drm/card0-eDP-1/edid"
