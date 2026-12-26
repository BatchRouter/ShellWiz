# Recording the screen on X11: a screen, an area and a window, with and without
# sound, the sign, and everything that ends a recording. Sound comes from test
# tones. Run with LIMIT=520.
window_manager
export PATH=$T/bin-record:$PATH
python3 -I "$S/pages/moving.py" >"$T/moving.log" 2>&1 &
desktop
videos=$HOME/Videos/Recordings
picture() { "$XT" still 3 shot "$T/record-$1.png"; }
now() { "$XT" shot "$T/record-$1.png"; }
check() { [ "$1" = "$2" ] && echo "OK: $3" || echo "NOT OK: $3: $1"; }
newest() { ls -t "$videos"/*.webm 2>/dev/null | head -1; }
count() { ls "$videos" 2>/dev/null | wc -l; }
recorder() { pgrep -f -- "--shot record-run" | head -1; }
program() { pgrep -f '^gst-launch-1.0' | head -1; }
running() { [ -n "$(recorder)$(program)" ] && echo yes || echo no; }
# about FILE NAME: size, length and number of pictures, and one picture of it.
about() {
    gst-discoverer-1.0 -v "$1" 2>&1 | grep -E "Duration|Width|Height|video:|audio:|VP8|Opus|Vorbis|Channels" | tr -s ' ' | tr '\n' ';'
    echo
    rm -rf "$T/frames"; mkdir -p "$T/frames"
    /usr/bin/gst-launch-1.0 -q filesrc location="$1" ! matroskademux ! vp8dec ! videoconvert ! pngenc ! \
        multifilesink location="$T/frames/%04d.png" >/dev/null 2>&1
    local all
    all=$(ls "$T/frames" | wc -l)
    echo "$2: $all pictures, $(md5sum "$T"/frames/*.png | awk '{print $1}' | uniq | wc -l) changes"
    cp "$T/frames/$(printf %04d $((all / 2))).png" "$T/video-$2.png"
}
# start: counts down, skips it and waits until the recorder runs.
go() {
    sleep 1.2; now "$1-count"; "$XT" key Return
    for _ in $(seq 50); do [ -n "$(program)" ] && return; sleep .1; done
    echo "NOT OK: $1 did not start"
}
ended() {
    for _ in $(seq 100); do [ "$(running)" = no ] && break; sleep .2; done
    check "$(running)" no "$1: nothing records any more"
    sleep 1.5; picture "$1-done"
}
close() { "$XT" key Escape sleep .8; }
ticks() { awk '{print $14+$15}' "/proc/$1/stat" 2>/dev/null || echo 0; }
taskbar=$(pgrep -o -f "^$BIN\$")

# It is found in search.
"$XT" key Super_L sleep 1.5 type "record the screen" sleep 1.5; picture 00-search
"$XT" key Escape sleep .8

# The screen, chosen in the picker.
"$BIN" --do record; sleep 2.5; picture 01-picker
"$XT" key s sleep .5; "$XT" key Return
go screen
sleep 1
a=$(ticks "$(program)") b=$(ticks "$(recorder)") c=$(ticks "$taskbar")
sleep 8
echo "processor in percent of one, over 8 s: program $((($(ticks "$(program)") - a) / 8)), recorder $((($(ticks "$(recorder)") - b) / 8)), taskbar $((($(ticks "$taskbar") - c) / 8))"
now 02-screen-records
"$BIN" --do record
ended screen
about "$(newest)" screen
check "$(count)" 1 "one file"
# Delete, in the message afterwards, moves it to the Trash.
read -r x y <<<"$(xwininfo -name "Record the screen" | awk '/Absolute upper-left X/{x=$NF} /Absolute upper-left Y/{y=$NF} END{print x, y}')"
"$XT" click $((x + 305)) $((y + 147)) sleep 2
check "$(count) $(ls "$XDG_DATA_HOME/Trash/files" | grep -c webm)" "0 1" "deleted into the Trash"

# An area: the frame is outside of it, and the sign ends it.
"$BIN" --do record; sleep 2.5; "$XT" key a sleep .5 drag 140 170 501 401
go area
sleep 3; now 03-area-records
check "$(xwininfo -root -tree | grep -c 'Recording frame')" 4 "four sides of a frame"
# Only one at a time: the same command ends it, and no other starts.
"$BIN" --do record
ended area
check "$(count)" 1 "one new file"
about "$(newest)" area
close

# A window, which moves while it is recorded.
"$BIN" --do record; sleep 2.5; "$XT" key w move 300 300 sleep .5; now 04-window-chosen; "$XT" click 300 300
go window
sleep 2; now 05-window-records
python3 -I "$S/pages/move_window.py" Moving 700 300
sleep 3; now 06-window-moved
# A click on the sign on the taskbar ends it.
"$XT" click 1132 876
ended window
about "$(newest)" window
close

# With the sound of the computer and the microphone.
"$BIN" --do record; sleep 2.5; "$XT" key s key o key m sleep .5; picture 07-sound-chosen
"$XT" key Return
go sound
sleep 4; now 08-sound-records
"$BIN" --do record
ended sound
about "$(newest)" sound
grep -c "pulsesrc device=made_up_speaker.monitor.*pulsesrc !.*audiomixer" "$T/launched"
echo "kept: $(cat "$XDG_CONFIG_HOME/ShellWiz/recording.json")"
close
"$BIN" --do record; sleep 2.5; picture 09-microphone-off-again
close

# The countdown can be given up.
before=$(count)
"$BIN" --do record; sleep 2.5; "$XT" key s key Return sleep 1.2 key Escape sleep 2
check "$(running) $(count)" "no $before" "cancelled: nothing was recorded"

# What is missing is said, and nothing happens.
: >"$T/missing"
"$BIN" --do record; sleep 2.5; "$XT" key s key Return sleep 2; picture 10-missing
check "$(running) $(count)" "no $before" "missing part: nothing was recorded"
rm "$T/missing"; close

# Starts a recording of the whole screen for one of the ends below.
again() { "$BIN" --do record; sleep 2.5; "$XT" key s key Return; go "$1"; sleep 2; }

again locked
dbus-send --session --type=signal /org/cinnamon/ScreenSaver org.cinnamon.ScreenSaver.ActiveChanged boolean:true
ended locked; about "$(newest)" locked; close

again sleeping
dbus-send --bus="$DBUS_SYSTEM_BUS_ADDRESS" --type=signal /org/freedesktop/login1 org.freedesktop.login1.Manager.PrepareForSleep boolean:true
ended sleeping; about "$(newest)" sleeping; close

again resized
xrandr -s 1024x768
sleep 1; echo "the screen is now $(xrandr | grep -o 'current [0-9]* x [0-9]*')"
ended resized; about "$(newest)" resized; close
xrandr -s "$SIZE"; size; sleep 2

"$BIN" --do record; sleep 2.5; "$XT" key w click 750 350; go gone
sleep 2; pkill -f "$S/pages/moving.py"
ended gone; about "$(newest)" gone; close

# Two displays have two taskbars, and both show the sign.
output=$(xrandr | awk '/ connected/{print $1; exit}')
half=$((${SIZE%x*} / 2)) high=${SIZE#*x}
xrandr --setmonitor '*Left' "$half/254x$high/238+0+0" "$output"
xrandr --setmonitor Right "$half/254x$high/238+$half+0" none
sleep 4
again displays
now 12-two-taskbars
"$BIN" --do record
ended displays; close
xrandr --delmonitor Right; xrandr --delmonitor Left; sleep 4

# A taskbar at a side.
echo '{"appearance":{"bar_position":"Left"}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
kill "$taskbar"; sleep 2; desktop; taskbar=$(pgrep -o -f "^$BIN\$")
again side
now 13-side-taskbar
"$BIN" --do record
ended side; close

# A crash of the shell must not leave anything that records.
again crash
r=$(recorder) p=$(program)
echo "before the crash: recorder $r, program $p, taskbar $taskbar"
kill -9 "$taskbar"
sleep 3
check "$(kill -0 "$r" 2>/dev/null || kill -0 "$p" 2>/dev/null; echo $?)" 1 "both ended with the taskbar"
check "$(running)" no "nothing records after the crash"
ls "$videos"/*.part 2>/dev/null && echo "NOT OK: a half file is left"
picture 11-after-crash
about "$(newest)" crash
ls -l "$videos" | tail -n +2 | awk '{print $5, $6, $7, $8, $9, $10, $11}'
grep -i -E "panic|Recorded|not seen|did not|could" "$T/shell.log" | head
