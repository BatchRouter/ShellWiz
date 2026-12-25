# The network picture of the bar in its five states, from a made-up service.
window_manager
: >"$CALLS"
PAGE=netbar python3 -I "$T/mock_base.py" "$CALLS" >"$T/netbar.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
echo wifi >"$T/netbar.state"
desktop
for state in wifi cable vpn nointernet off; do
    echo "$state" >"$T/netbar.state"
    "$XT" move 700 300 sleep 2 still shot "$T/netbar-$state.png"
done
grep -i panic "$T/shell.log"
cat "$T/netbar.mock"
