# The scale of the screen changes to 200% and back. The bar has to follow.
window_manager
/usr/libexec/csd-xsettings >"$OUT/xsettings.log" 2>&1 &
sleep 1
scale() {
    python3 -I - "$1" <<'P'
import sys
from gi.repository import Gio, GLib
name, path = "org.cinnamon.Muffin.DisplayConfig", "/org/cinnamon/Muffin/DisplayConfig"
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
call = lambda method, args: bus.call_sync(name, path, name, method, args, None, 0, 5000, None)
serial, monitors, *_ = call("GetCurrentState", None).unpack()
spec, modes, _ = monitors[0]
mode = next(mode[0] for mode in modes if mode[6].get("is-current"))
logical = [(0, 0, float(sys.argv[1]), 0, True, [(spec[0], mode, {})])]
call("ApplyMonitorsConfig", GLib.Variant("(uua(iiduba(ssa{sv}))a{sv})", (serial, 1, logical, {})))
P
}
# bar SCALE: the bar's depth, the end of its window and the part that shows.
bar() {
    local info top height part depth
    for _ in $(seq 30); do
        info=$(xwininfo -name "ShellWiz Taskbar" -shape)
        top=$(awk '/Absolute upper-left Y/{print $NF}' <<<"$info")
        height=$(awk '/ Height:/{print $NF}' <<<"$info")
        part=$(grep -o 'Window shape extents:.*' <<<"$info" | grep -o '[0-9]*$')
        depth=$(xprop -name "ShellWiz Taskbar" _NET_WM_STRUT | grep -o '[0-9]*$')
        [ "$depth" = $((48 * $1)) ] && [ $((top + height)) = "${SIZE#*x}" ] && [ "$part" -lt "$height" ] && {
            echo "$1: right"
            return
        }
        sleep .1
    done
    echo "$1: THE BAR IS NOT IN ITS PLACE. Window $top+$height, visible from $part, reserved $depth"
}
desktop
bar 1
for round in 1 2 3; do
    for size in 2 1 3 1; do
        scale $size
        bar $size
        [ $round = 1 ] && "$XT" still shot "$T/scale-$size.png"
    done
done
# Faster than the bar can follow.
for size in 2 1 2 1 3 2 1; do scale $size; done
bar 1
"$BIN" --toggle
"$XT" sleep .8 still shot "$T/scale-start.png"
grep -i panic "$T/shell.log"
