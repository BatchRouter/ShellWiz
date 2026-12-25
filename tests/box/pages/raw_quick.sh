# The quick panel: its tiles, one that refuses, and changing their order.
window_manager
export PATH=$T/bin:$PATH
: >"$CALLS"
PAGE=quick python3 -I "$T/mock_base.py" "$CALLS" >"$T/quick.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
picture() { "$XT" move 700 200 still shot "$T/quick-$1.png"; }
desktop
# Without a battery there is no third sign, and the sound sign opens the mixer.
if [ -e "$T/no-battery" ]; then
    "$XT" rclick 1261 875 sleep 1.5; picture 1-panel
else
    "$XT" click 1286 875 sleep 1.5; picture 1-panel
fi
source "$T/quick.steps"
echo "calls:"
cat "$CALLS"
cat "$HOME/.config/ShellWiz/quick.json" 2>/dev/null
grep -i panic "$T/shell.log"
