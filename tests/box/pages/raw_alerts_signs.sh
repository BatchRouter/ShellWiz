# The signs by the tray: a made-up stick that is busy once and then removed, and
# a made-up sound service that has a microphone, a camera and the screen in use.
window_manager
picture() { "$XT" still shot "$T/alerts_signs-$1.png"; }
: >"$CALLS"
source "$T/before_disks.sh"
mkdir -p "$T/bin-signs"
export PATH=$T/bin-signs:$PATH
cat >"$T/bin-signs/pw-dump" <<'END'
#!/bin/sh
# Tells everything once, and with --monitor what comes later as well.
echo "pw-dump $*" >>"$CALLS"
said=
while :; do
    now=$(cat "$T/recording")
    [ "$now" = "$said" ] || printf '%s\n' "$now"
    said=$now
    [ "$1" = --monitor ] || exit 0
    sleep .2
done
END
cat >"$T/bin-signs/pactl" <<'END'
#!/bin/sh
case $1 in
    get-source-mute) echo "Mute: $(cat "$T/muted" 2>/dev/null || echo no)" ;;
    set-source-mute) echo "pactl $*" >>"$CALLS"; [ "$3" = 1 ] && echo yes >"$T/muted" || echo no >"$T/muted" ;;
esac
END
chmod +x "$T"/bin-signs/*
python3 - >"$T/recording" <<'END'
import json
def node(number, kind, **props):
    return {'id': number, 'type': 'PipeWire:Interface:Node', 'info': {'state': 'running', 'props': {'media.class': kind, **props}}}
def link(number, source, target):
    return {'id': number, 'type': 'PipeWire:Interface:Link', 'info': {'output-node-id': source, 'input-node-id': target}}
print(json.dumps([
    node(10, 'Audio/Source'), node(12, 'Video/Source'), node(13, 'Video/Source', **{'node.name': 'xdg-desktop-portal'}),
    node(20, 'Stream/Input/Audio', **{'application.name': 'Chat'}), node(22, 'Stream/Input/Video', **{'application.name': 'Camera app'}),
    node(24, 'Stream/Input/Video', **{'application.name': 'Caller'}),
    link(30, 10, 20), link(31, 12, 22), link(32, 13, 24)]))
END
PAGE=disks python3 -I "$T/mock_base.py" "$CALLS" >"$T/disks.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
desktop
"$XT" sleep 2 move 1159 875 sleep .8 shot "$T/alerts_signs-1-bar.png"
"$XT" click 1159 875 sleep 1; picture 2-drives
# The stick is busy the first time.
"$XT" click 1210 797 sleep 1.5; picture 3-busy
"$XT" click 1210 749 sleep 2; picture 4-removed
"$XT" key Escape sleep .8; picture 5-gone
"$XT" move 1095 875 sleep .8 shot "$T/alerts_signs-6-tooltip.png"
"$XT" click 1095 875 sleep 1; picture 7-uses
"$XT" click 1180 668 sleep 1.5; picture 8-muted
"$XT" key Escape sleep .5
# The links are gone, and nothing asks for them.
echo '[{"id":30,"info":null},{"id":31,"info":null},{"id":32,"info":null}]' >"$T/recording"
"$XT" sleep 1; picture 9-nothing
listening() { pgrep -f "$T/bin-signs/pw-dump" | wc -l; }
echo "listening: $(listening)"
# The switches are on the page of the taskbar.
"$BIN" --settings taskbar; sleep 1.5
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
"$XT" move $((WX + 600)) $((WY + 400)) wheel 40 sleep 1 wheel -3 sleep 1; picture 10-page
"$XT" click $((WX + 947)) $((WY + 605)) sleep 1; picture 11-turned-off
"$XT" click $((WX + 947)) $((WY + 645)) sleep 1
echo "listening after it was turned off: $(listening)"
"$XT" click $((WX + 947)) $((WY + 645)) sleep 1
echo "and turned on again: $(listening)"
echo "calls:"; cat "$CALLS"
grep -i panic "$T/shell.log"
