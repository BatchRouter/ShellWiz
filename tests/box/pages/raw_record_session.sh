# Recording in our own session: the key, the pictures that come one by one from
# the window manager, a window that moves, and a crash of the taskbar.
size
export PATH=$T/bin-record:$PATH XDG_CURRENT_DESKTOP=Wiz:X-Cinnamon
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
echo '{"appearance": {"animations": false}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
libraries=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
videos=$HOME/Videos/Recordings
picture() { "$XT" still 3 shot "$T/own-$1.png"; }
now() { "$XT" shot "$T/own-$1.png"; }
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
newest() { ls -t "$videos"/*.webm 2>/dev/null | head -1; }
recorder() { pgrep -f -- "--shot record-run" | head -1; }
program() { pgrep -f '^gst-launch-1.0' | head -1; }
running() { [ -n "$(recorder)$(program)" ] && echo yes || echo no; }
ticks() { awk '{print $14+$15}' "/proc/$1/stat" 2>/dev/null || echo 0; }
about() {
    gst-discoverer-1.0 -v "$1" 2>&1 | grep -E "Duration|Width|Height" | tr -s ' ' | tr '\n' ';'
    echo
    rm -rf "$T/frames"; mkdir -p "$T/frames"
    /usr/bin/gst-launch-1.0 -q filesrc location="$1" ! matroskademux ! vp8dec ! videoconvert ! pngenc ! \
        multifilesink location="$T/frames/%04d.png" >/dev/null 2>&1
    local all
    all=$(ls "$T/frames" | wc -l)
    echo "$2: $all pictures"
    cp "$T/frames/$(printf %04d $((all / 2))).png" "$T/video-$2.png"
}
go() {
    sleep 2; "$XT" key Return
    for _ in $(seq 60); do [ -n "$(program)" ] && return; sleep .1; done
    echo "NOT OK: $1 did not start"
}
ended() {
    for _ in $(seq 100); do [ "$(running)" = no ] && break; sleep .2; done
    check "$(running)" no "$1: nothing records any more"
    sleep 2; picture "$1-done"; "$XT" key Escape sleep 1
}
sleep 5
inner env LD_LIBRARY_PATH="$libraries" "$LABWC_ROOT/usr/bin/foot" --title Counting \
    --window-size-pixels 500x300 sh -c 'i=0; while :; do i=$((i + 1)); printf "\r%s   " $i; sleep .05; done' >"$T/foot.log" 2>&1 &
sleep 2
"$XT" focus

"$XT" key Super_L+Shift_L+r sleep 3; picture 1-key
"$XT" key s key Return
go screen
sleep 1
w=$(pgrep -o wiz-windows)
a=$(ticks "$(program)") b=$(ticks "$(recorder)") c=$(ticks "$w")
sleep 8
echo "processor in percent of one, over 8 s: program $((($(ticks "$(program)") - a) / 8)), recorder $((($(ticks "$(recorder)") - b) / 8)), window manager $((($(ticks "$w") - c) / 8))"
now 2-screen-records
"$XT" key Super_L+Shift_L+r
ended screen
about "$(newest)" screen

"$XT" key Super_L+Shift_L+r sleep 3 key a drag 200 150 700 500
go area
sleep 4; now 3-area-records
"$XT" key Super_L+Shift_L+r
ended area
about "$(newest)" area

"$XT" key Super_L+Shift_L+r sleep 3 key w move 600 450 sleep .5 click 600 450
go window
sleep 2; now 4-window-records
# Dragged by its header while it is recorded, and then given another size.
"$XT" drag 620 275 900 420 sleep 3; now 5-window-moved
check "$(running)" yes "a window that moves is still recorded"
"$XT" key Super_L+Right
ended window
about "$(newest)" window

"$XT" key Super_L+Shift_L+r sleep 3 key s key Return
go crash
sleep 3
r=$(recorder) p=$(program) taskbar=$(ps -o ppid= -p "$r" | tr -d ' ')
echo "before the crash: recorder $r, program $p, taskbar $taskbar"
kill -9 $taskbar
sleep 4
check "$(kill -0 "$r" 2>/dev/null || kill -0 "$p" 2>/dev/null; echo $?)" 1 "both ended with the taskbar"
about "$(newest)" crash
cat "$HOME/.local/state/ShellWiz/ShellWiz.log" | grep -E "Recorded|panic|did not|could|not seen|failed|ERROR|WARN" | cut -c1-200 | head -30
