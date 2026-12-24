sleep 2
sleep 1
search typing
if [ "$STEP" = more ]; then
  scroll(){ $T/scroll.py $((WX+600)) $((WY+400)) $1; }
  at 324 414 .8; scroll 4; shot 6
  at 943 124 1; at 904 164 1; at 824 244 .8; shot 7; at 824 320 1.5; shot 8
  at 926 309 .8; shot 9; at 943 349 1.5; shot 10
  cat $XDG_CONFIG_HOME/glib-2.0/settings/keyfile | grep -A6 input-sources >> $CALLS
  return
fi
[ -n "$MISSING" ] && { shot 4; return; }
at 480 364 .8; shot 2                               # open the switch choices
at 440 440 1.5; shot 3                              # the first combination
