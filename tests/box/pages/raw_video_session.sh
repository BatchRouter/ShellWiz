# A video behind the icons in our own session: it moves, stands still under a
# maximized window, in full screen and while the screen is dark, and goes on
# afterwards. Run with LIMIT=150, and once more with LOOK=light.
size
gst-inspect-1.0 --exists vp8enc 2>/dev/null || {
    echo "UNVERIFIED: nothing was shown, GStreamer is not here."
    return
}
windows=$S/../../window-manager/target/debug/wiz-windows
libraries="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu"
mkdir -p "$XDG_CONFIG_HOME/ShellWiz" "$XDG_CONFIG_HOME/autostart"
touch "$XDG_CONFIG_HOME/ShellWiz/welcomed"
printf '[Desktop Entry]\nHidden=true\n' >"$XDG_CONFIG_HOME/autostart/mintwelcome.desktop"
gst-launch-1.0 -q videotestsrc num-buffers=120 pattern=smpte horizontal-speed=8 ! \
    video/x-raw,width=1280,height=720,framerate=24/1 ! vp8enc deadline=1 cpu-used=8 threads=4 ! \
    webmmux ! filesink location="$T/moving.webm"
echo "{\"mode\":\"video\",\"before\":\"system\",\"video\":\"$T/moving.webm\"}" \
    >"$XDG_CONFIG_HOME/ShellWiz/wallpaper.json"
# Our window manager is told of it once, when the session starts.
gsettings set org.cinnamon.desktop.session idle-delay 80
SECONDS=0
LD_LIBRARY_PATH=$libraries "$windows" --window "$SIZE" -- env -u LD_LIBRARY_PATH "$BIN" --session >"$T/windows.log" 2>&1 &
for _ in $(seq 100); do grep -q "^DISPLAY=" "$T/windows.log" && break; sleep .1; done
inner() {
    env "WAYLAND_DISPLAY=$(sed -n 's/^WAYLAND_DISPLAY=//p' "$T/windows.log")" \
        "DISPLAY=$(sed -n 's/^DISPLAY=//p' "$T/windows.log")" "$@"
}
moving() {
    "$XT" shot "$T/video_session-$1.png" sleep .7 shot "$T/video_session-$1-later.png"
    ! cmp -s "$T/video_session-$1.png" "$T/video_session-$1-later.png"
}
plays() { if moving "$1"; then echo "OK $1: it moves"; else echo "WRONG $1: it stands still"; fi; }
players() {
    awk '{n=$2; sub(/^.*\) /,""); if (n ~ /gst-launch/) s+=$12+$13} END{print s+0}' /proc/[0-9]*/stat 2>/dev/null
}
# What cannot be seen is told by the player: it takes no time.
rests() {
    local before after
    before=$(players); sleep 4; after=$(players)
    if [ $((after - before)) -le 4 ]; then echo "OK $1: it rests"; else echo "WRONG $1: $((after - before)) hundredths in 4 seconds"; fi
}
sleep 9
plays 1-playing
for how in max full; do
    inner env GDK_BACKEND=wayland "$T/video_window.py" $how >>"$T/app.log" 2>&1 & window=$!
    sleep 3
    rests "2-$how"
    # The app itself is started by the shell that was put in the background.
    kill $(pgrep -P $window) $window
    sleep 2
    plays "3-after-$how"
done
sleep $((SECONDS < 90 ? 90 - SECONDS : 1))
"$XT" shot "$T/video_session-4-dark.png"
rests 4-dark
"$XT" move 700 300 move 720 320 sleep 3
plays 5-light
grep -i panic "$T/windows.log" | head
