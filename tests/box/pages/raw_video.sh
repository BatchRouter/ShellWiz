# A video behind the icons: it moves, it stands still and costs next to nothing
# while a window covers it, in full screen, on a made-up battery, in power
# saving and with animations off, it goes on afterwards, and a broken or a
# missing file brings the picture from before back. Prints OK or WRONG and the
# processor time. Run with SIZE=1920x1080 LIMIT=330.
window_manager
for part in vp8enc vp8dec webmmux videoflip videorate videoscale; do
    gst-inspect-1.0 --exists "$part" 2>/dev/null && continue
    echo "UNVERIFIED: nothing was shown, GStreamer or its part $part is not here."
    return
done
export PATH=$T/bin:$PATH
: >"$CALLS"
PAGE=video python3 -I "$T/mock_base.py" "$CALLS" >"$T/video.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME/ShellWiz"
echo a >"$HOME/Desktop/notes.txt"
# Bars that move sideways, five seconds, made here.
gst-launch-1.0 -q videotestsrc num-buffers=120 pattern=smpte horizontal-speed=8 ! \
    video/x-raw,width=1920,height=1080,framerate=24/1 ! vp8enc deadline=1 cpu-used=8 threads=4 ! \
    webmmux ! filesink location="$T/moving.webm"
cp "$T/moving.webm" "$T/kept.webm"
gsettings set org.cinnamon.desktop.background picture-uri \
    "'file:///usr/share/backgrounds/linuxmint-wallpapers/rapciu_pearl.png'"
gsettings set org.cinnamon.desktop.background picture-options zoom
chosen() {
    echo "{\"mode\":\"video\",\"before\":\"system\",\"video\":\"$T/moving.webm\"}" \
        >"$XDG_CONFIG_HOME/ShellWiz/wallpaper.json"
}
# ticks NAMES: processor time so far, in hundredths of a second.
ticks() {
    awk -v names="$1" '{n=$2; sub(/^.*\) /,""); if (n ~ names) s+=$12+$13+$14+$15} END{print s+0}' \
        /proc/[0-9]*/stat 2>/dev/null
}
cost() {
    local a b c d
    a=$(ticks 'shellwiz|gst-launch') c=$(ticks .)
    sleep 6
    b=$(ticks 'shellwiz|gst-launch') d=$(ticks .)
    echo "$1: desktop and player $(((b - a) / 6))%, whole box $(((d - c) / 6))% of one core"
}
# Two pictures of the desktop a moment apart differ while the video moves.
moving() {
    "$XT" move 1900 1000 sleep .3 shot "$T/video-$1.png" sleep .7 shot "$T/video-$1-later.png"
    ! cmp -s "$T/video-$1.png" "$T/video-$1-later.png"
}
plays() { if moving "$1"; then echo "OK $1: it moves"; else echo "WRONG $1: it stands still"; fi; }
stands() { if moving "$1"; then echo "WRONG $1: it moves"; else echo "OK $1: it stands still"; fi; }
power() { echo "$1" >"$T/power"; }

desktop
cost "without a video"
chosen
sleep 5
plays 1-playing
cost "playing"
# Half a desktop can still be seen.
sleep 1
"$T/video_window.py" half & window=$!
sleep 1.5
plays 2-half
kill $window
"$T/video_window.py" max & window=$!
sleep 1.5
cost "under a maximized window"
"$XT" shot "$T/video-3-covered.png"
kill $window
sleep 2
plays 4-after
"$T/video_window.py" full & window=$!
sleep 1.5
cost "under full screen"
kill $window

power battery
sleep 7
stands 5-battery
cost "on battery"
power ""
sleep 7
plays 6-mains
power power-saver
sleep 7
stands 7-saver
power ""
sleep 7
gsettings set org.cinnamon.desktop.interface enable-animations false
sleep 2
stands 8-calm
cost "with animations off"
gsettings set org.cinnamon.desktop.interface enable-animations true
sleep 2
plays 9-again
"$BIN" --settings desktop
sleep 3
"$XT" shot "$T/video-10-page.png"
"$XT" key Alt_L+F4
sleep 1
# A file that is no video takes its place, as another program would save it.
head -c 200000 /dev/urandom >"$T/junk" && mv "$T/junk" "$T/moving.webm"
sleep 8
stands 11-broken
"$BIN" --settings desktop
sleep 3
"$XT" shot "$T/video-12-broken-page.png"
"$XT" key Alt_L+F4
sleep 1
# And gone altogether: a new choice, then the file is removed.
cp "$T/kept.webm" "$T/moving.webm"
sleep 32
plays 13-back
rm "$T/moving.webm"
sleep 8
stands 14-gone
"$XT" shot "$T/video-14-gone.png"
echo "Video:"
grep -ih "video\|panic" "$T/shell.log"
