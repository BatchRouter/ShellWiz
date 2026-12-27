#!/bin/bash
# Runs inside the box: starts a screen and a window manager, then the case.
exec >"$OUT/out.txt" 2>&1
unset LD_LIBRARY_PATH
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME"
# Without -noreset, the screen starts over whenever its last program closes.
# Without a graphics card it must not look for one.
Xwayland ":$SCREEN" -geometry "$SIZE" -ac -noreset ${SOFTWARE:+-shm} >"$OUT/screen.log" 2>&1 &
screen=$!
export DISPLAY=:$SCREEN XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 QT_QPA_PLATFORM=xcb
unset WAYLAND_DISPLAY
for _ in $(seq 200); do xprop -root >/dev/null 2>&1 && break; sleep .1; done
if ! xprop -root >/dev/null 2>&1; then
    echo "THE SCREEN DID NOT START"
    kill "$LABWC_PID"
    exit 1
fi
export GSETTINGS_BACKEND=keyfile XDG_CONFIG_DIRS=/etc/xdg XDG_DATA_DIRS=/usr/local/share:/usr/share
export XDG_CURRENT_DESKTOP=X-Cinnamon
# A blinking text cursor would make every picture different.
gsettings set org.cinnamon.desktop.interface cursor-blink false
DBUS_SYSTEM_BUS_ADDRESS=$(dbus-daemon --config-file="$S/bus.conf" --print-address --fork)
export DBUS_SYSTEM_BUS_ADDRESS

# The invisible screen can still change its size in the first second, so the
# size has to hold for a moment.
size() {
    local held=0
    for _ in $(seq 40); do
        if xrandr 2>/dev/null | grep -q "current ${SIZE%x*} x ${SIZE#*x}"; then
            held=$((held + 1))
            [ $held -ge 5 ] && return
        else
            held=0
            xrandr -s "$SIZE" 2>/dev/null
        fi
        sleep .2
    done
    echo "THE SCREEN DID NOT GET THE SIZE $SIZE"
    exit 1
}
window_manager() {
    muffin "$@" >"$OUT/muffin.log" 2>&1 &
    for _ in $(seq 60); do
        xprop -root _NET_SUPPORTING_WM_CHECK 2>/dev/null | grep -q "window id" && break
        sleep .1
    done
    size
}
# desktop: starts the program and waits until the desktop is drawn.
desktop() {
    "$BIN" >"$T/shell.log" 2>&1 &
    for _ in $(seq 60); do
        xprop -name "ShellWiz Desktop" _NET_WM_OPAQUE_REGION 2>/dev/null | grep -q = && break
        sleep .2
    done
    "$XT" sleep 1.5 still
}
# Around our windows is see-through room for their shadow. The cases count from
# what people see of a window, so that room is left out here.
xwininfo() {
    local room=
    case ${1-} in
        -name | -id) room=$(xprop "$1" "$2" _GTK_FRAME_EXTENTS 2>/dev/null | sed -n 's/.*= \([0-9]*\),.*/\1/p') ;;
    esac
    command xwininfo "$@" | awk -v room="${room:-0}" '
        / Absolute upper-left [XY]:/ {sub(/-?[0-9]+$/, $NF + room)}
        / (Width|Height):/ {sub(/[0-9]+$/, $NF - 2 * room)}
        {print}'
    return "${PIPESTATUS[0]}"
}
# at X Y [seconds]: clicks inside the settings window, which is 1000x724.
at() { "$XT" click $((WX + $1)) $((WY + $2)) sleep "${3:-.4}"; }
# shot NAME: saves the screen as <case>-NAME.png.
shot() { "$XT" move $((WX + 990)) $((WY + 400)) still shot "$T/$PAGE-$1.png"; }
# search WORD: opens the settings page with this id.
search() {
    local id=$1
    case $1 in
        away) id=lock ;; currency) id=language ;; typing) id=keyboard ;; wallpaper) id=desktop ;;
        timezone) id=clock ;; movement) id=themes ;;
    esac
    "$BIN" --settings "$id"
    sleep .8
}

# LOOK="light contrast": the same case in other colors. A case that writes the
# options itself is dark again.
if [ -n "$LOOK" ]; then
    mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$XDG_CONFIG_HOME/shellwiz"
    tr ' ' '\n' <<<"$LOOK" >"$XDG_CONFIG_HOME/shellwiz/look.txt"
    [[ $LOOK != *light* ]] ||
        echo '{"appearance":{"brightness":"Light"}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
fi

if [ -f "$T/raw_$PAGE.sh" ]; then
    source "$T/raw_$PAGE.sh"
else
    window_manager
    fakes=$T/bin
    case $PAGE in
        accounts | layouts | lock_screen | language) fakes=$T/bin-2:$fakes ;;
        updates* | firewall | vpn | backup) fakes=$T/bin-3:$fakes ;;
        apps*) fakes=$T/bin-apps:$fakes ;;
    esac
    export PATH=$fakes:$PATH
    : >"$CALLS"
    python3 -I "$T/mock_base.py" "$CALLS" >"$T/$PAGE.mock" 2>&1 &
    for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
    [ -f "$T/before_$PAGE.sh" ] && source "$T/before_$PAGE.sh"
    "$BIN" >"$T/$PAGE.log" 2>&1 &
    sleep 2.5
    "$BIN" --settings
    sleep 1.2
    eval "$(xwininfo -name Settings 2>/dev/null |
        awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
    : "${WX:=220}" "${WY:=52}"
    source "$T/case_$PAGE.sh"
    echo "calls:"
    cat "$CALLS"
    grep -i panic "$T/$PAGE.log"
fi
kill $(jobs -p) 2>/dev/null
wait "$screen" 2>/dev/null
kill "$LABWC_PID"
