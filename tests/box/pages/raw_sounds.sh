# Our own sounds: chosen on the page Sound, written as a sound theme, played
# for a notification, and given back. The program that plays them is a stand-in
# that writes down what it was asked for. Says OK or WRONG. LIMIT=120
mkdir -p "$T/fake"
printf '#!/bin/sh\necho "$1" >>"%s/played.txt"\n' "$T" >"$T/fake/pw-play"
chmod +x "$T/fake/pw-play"; : >"$T/played.txt"
export PATH="$T/fake:$PATH"
C=org.cinnamon.sounds; D=org.cinnamon.desktop.sound
all() { for key in $C:notification-file $C:plug-file $C:login-file $C:tile-file $D:volume-sound-file $D:theme-name; do gsettings get ${key%:*} ${key#*:}; done | tr '\n' ' '; }
says() { [ "$2" = "$3" ] && echo "OK    $1" || echo "WRONG $1: $2, not $3"; }
heard() { for _ in $(seq 40); do grep -q "$2" "$T/played.txt" && { echo "OK    $1"; return; }; sleep .1; done; echo "WRONG $1: $(cat "$T/played.txt")"; }
gsettings set $C plug-file /usr/share/sounds/of-mine.oga
before=$(all); echo "$before"
window_manager
desktop
"$BIN" --settings sound
"$XT" sleep 2.5 move 900 500 wheel "5" sleep 1 still 3 shot "$T/$PAGE-1-card.png"
"$XT" click "527" "418"
heard "a sound can be heard before the choice" message-new-instant
says "listening changes nothing" "$(all)" "$before"
"$XT" click "1167" "371" sleep 1.5
F="$XDG_DATA_HOME/sounds/Wiz/stereo"
says "every event has our file" "$(all)" "'$F/message-new-instant.wav' '$F/device-added.wav' '$F/service-login.wav' '$F/window-switch.wav' '$F/audio-volume-change.wav' 'Wiz' "
"$XT" still 3 shot "$T/$PAGE-2-on.png"
: >"$T/played.txt"
notify-send -a Letters "A letter" "From nobody"; heard "a notification is heard" message-new-instant
sleep .5; : >"$T/played.txt"
notify-send -u critical -a Letters "Out of paper"; heard "an urgent one sounds different" dialog-warning
sleep .5; : >"$T/played.txt"
notify-send -h boolean:suppress-sound:true -a Letters "Quiet"; sleep 1
says "one that wants no sound has none" "$(cat "$T/played.txt")" ""
du -sk "$XDG_DATA_HOME/sounds/Wiz" | cut -f1
python3 -I - "$F" <<'P'
import sys, wave, glob
for path in sorted(glob.glob(sys.argv[1] + "/*.wav")):
    with wave.open(path) as sound:
        assert (sound.getnchannels(), sound.getsampwidth(), sound.getframerate()) == (2, 2, 48000), path
        assert sound.getnframes() * 4 == len(sound.readframes(10**9)), path
print("OK    every file is whole")
P
# One of them is chosen by hand meanwhile, and stays.
gsettings set $C tile-file /usr/share/sounds/another.oga
"$XT" click "1167" "371" sleep 1.5
says "the ones from before are back" "$(all)" "${before/\/usr\/share\/mint-artwork\/sounds\/tile.oga/\/usr\/share\/sounds\/another.oga}"
"$XT" still 3 shot "$T/$PAGE-3-off.png"
