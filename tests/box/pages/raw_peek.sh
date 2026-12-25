# Peek: resting on a preview over the taskbar shows only that window, in our
# own session. Also a minimized one, and without animations.
size
export XDG_CURRENT_DESKTOP=Wiz:GNOME
mkdir -p "$XDG_CONFIG_HOME/autostart" "$XDG_CONFIG_HOME/ShellWiz" "$XDG_DATA_HOME/applications"
for file in /etc/xdg/autostart/*.desktop; do
    printf '[Desktop Entry]\nType=Application\nName=None\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/${file##*/}"
done
libraries=$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu
for name in Notes Paper; do
    printf '#!/bin/sh\nLD_LIBRARY_PATH=%s exec %s --app-id org.made.%s --title "$1" --window-size-pixels 500x300 sh -c "stty -echo; echo $1; exec cat"\n' \
        "$libraries" "$LABWC_ROOT/usr/bin/foot" $name >"$T/$name"
    chmod +x "$T/$name"
    printf '[Desktop Entry]\nType=Application\nName=%s\nIcon=text-editor\nExec=%s\n' $name "$T/$name" \
        >"$XDG_DATA_HOME/applications/org.made.$name.desktop"
done
env LD_LIBRARY_PATH="$libraries" "$S/../../window-manager/target/debug/wiz-windows" --window "$SIZE" -- \
    env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
WIZ_WINDOWS=$(sed -n "s/^WIZ_WINDOWS=//p" "$T/windows.log")
export WIZ_WINDOWS
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
desk() { python3 -I "$S/desk.py" "$@"; }
number() { desk list | awk -v name="'$1'" '$3 == name {print $1; exit}'; }
ask() { desk ask "$1" >/dev/null; }
place() { ask "{\"do\":\"place\",\"id\":$(number "$1"),\"area\":[$2]}"; }
picture() { "$XT" still 2 shot "$T/peek-$1.png"; }
sleep 4
inner "$T/Notes" One & sleep 1
inner "$T/Notes" Two & sleep 1
inner "$T/Paper" Three & sleep 1.5
place One 120,80,720,500
place Two 420,160,1100,600
place Three 300,120,1000,640
# Where the buttons and the two cards are on a screen of 1440x900.
open() { "$XT" move 700 300 sleep .8 move 924 870 sleep .1 move 924 876 sleep 1.2; }
one() { "$XT" move 815 780; }
two() { "$XT" move 1033 780; }
film() { "$S/film.py" "$T/peek-$1.png" 1.3 0 0 1440 840 >"$T/film-$1.txt" & filming=$!; sleep .1; }
filmed() { wait $filming; cat "$T/film-$1.txt"; }
open; picture 1-previews
film 2-fading; one; filmed 2-fading
picture 3-one
two; "$XT" sleep .15 shot "$T/peek-4-two.png"
film 5-back; "$XT" move 700 300; filmed 5-back
picture 5-left
ask "{\"do\":\"minimize\",\"id\":$(number One)}"; sleep .5
open; one; "$XT" sleep 1 still 2 shot "$T/peek-6-minimized.png"
desk is One minimized
film 7-click; "$XT" click 815 780; filmed 7-click
picture 8-clicked; desk is One active
open; two; sleep 1; ask "{\"do\":\"close\",\"id\":$(number Two)}"; picture 9-closed
desk list
inner "$T/Notes" Two & sleep 1.5
place Two 420,160,1100,600
ask '{"do":"animate","on":false}'
open; film 10-still; one; filmed 10-still
picture 11-still
# The shell ends during a peek.
bar=$(pgrep -f -- "^$BIN --session" | head -1)
kill -9 "$bar"; "$XT" sleep .3 shot "$T/peek-12-shell-gone.png"
sleep 5
inner "$BIN" --settings taskbar & sleep 3
"$XT" move 720 450 sleep .2; for turn in 1 2 3 4 5 6 7 8; do "$XT" wheel 6 sleep .5 shot "$T/peek-13-settings-$turn.png"; done
desk list
grep -i panic "$T/windows.log"
echo "--- window manager"; cat "$T/windows.log"
