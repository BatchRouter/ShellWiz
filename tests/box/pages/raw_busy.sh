# The battery view of the quick panel names the apps that keep the processor
# busiest. The batteries and the busy apps are made up.
window_manager
export PATH=$T/bin:$T/fakes:$PATH
apps=$XDG_DATA_HOME/applications
mkdir -p "$T/fakes" "$apps"
cp "$(command -v bash)" "$T/fakes/cruncher"
printf '[Desktop Entry]\nType=Application\nName=Number Cruncher\nExec=%s/fakes/cruncher\n' "$T" >"$apps/cruncher.desktop"
: >"$CALLS"
PAGE=quick python3 -I "$T/mock_base.py" "$CALLS" >"$T/quick.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
picture() { "$XT" move 700 200 still shot "$T/busy-$1.png"; }
desktop
cruncher -c 'while :; do :; done' &
busy=$!
"$XT" click 1286 875 sleep 1.5 click 1307 253 sleep 3; picture 1-battery
kill $busy
sleep 11; picture 2-later
