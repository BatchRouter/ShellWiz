# Online accounts with a made-up service: a switch, one that is refused, a
# question that is cancelled and one that removes, and signing in.
window_manager
mkdir -p "$T/tools" "$XDG_CONFIG_HOME"
printf '#!/bin/sh\necho "window for signing in" >>"%s"\ntouch "%s"\n' "$T/calls" "$T/signed-in" >"$T/tools/gnome-online-accounts-gtk"
chmod +x "$T/tools/gnome-online-accounts-gtk"
export PATH=$T/tools:$PATH
: >"$T/calls"
python3 -I "$T/goa_mock.py" "$T/calls" "$T/signed-in" >"$T/goa.log" 2>&1 &
mock=$!
for _ in $(seq 50); do grep -q ready "$T/calls" && break; sleep .1; done
desktop
app=$!
"$BIN" --settings online; sleep 1.5
eval "$(xwininfo -name Settings 2>/dev/null |
    awk '/Absolute upper-left X/{print "WX="$NF} /Absolute upper-left Y/{print "WY="$NF}')"
# The window takes the whole screen, so that all of the page is seen.
"$XT" click $((WX + 933)) $((WY + 26)) sleep 1.5
picture() { "$XT" move 900 1300 still 2 shot "$T/online-$1.png"; }
press() { "$XT" click "$1" "$2" sleep "${3:-1}"; }
picture 1-list
press 1864 207; picture 2-mail-off
press 1864 660; picture 3-refused
press 306 701; picture 4-asked
press 422 746; picture 5-kept
# "Sign in" is below the four cards, and one more card comes above it.
press 290 1156 2; picture 6-signed-in
press 306 368; press 306 413 1.5; picture 7-removed
kill $app $mock; wait $app 2>/dev/null
cat "$T/calls" "$T/goa.log"
grep -i panic "$T/shell.log"
