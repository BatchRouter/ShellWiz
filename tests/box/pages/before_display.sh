# Scenario in display.scenario: real (Muffin's own service), two, refuse, none.
SC=$(cat $T/display.scenario 2>/dev/null || echo two)
if [ $SC != real ]; then
  export SHELLWIZ_DISPLAY_BUS=test.DisplayConfig
  python3 -I $T/fake_display.py $CALLS $SC > $T/display.fake 2>&1 &
  for i in $(seq 50); do grep -q 'fake ready' $CALLS && break; sleep .1; done
fi
rm -f $CALLS.plug
