sleep 2; search away; sleep .5
if [ "$STEP" = more ]; then
  scroll(){ $T/scroll.py $((WX+600)) $((WY+400)) $1; }
  scroll 20; at 324 613 .8; scroll 20; shot 6
  at 943 493 1; scroll 20; at 880 453 .8; shot 7
  at 800 572 1.2; echo "org.cinnamon.desktop.screensaver show-clock" > $T/refuse; at 943 213 1.5; shot 8
  grep -A12 "desktop/screensaver\]" $XDG_CONFIG_HOME/glib-2.0/settings/keyfile >> $CALLS
  return
fi
[ -n "$MISSING" ] && { shot 5; return; }
at 943 382 1                                       # show notifications
at 870 159 .8; shot 2                              # idle delay choices
at 850 239 1                                       # one of them
at 400 527; $XT key Control_L+a type 'back at 3' sleep .5; shot 3
$XT key Return sleep 1.2                           # save the message
echo "org.cinnamon.desktop.screensaver lock-enabled" > $T/refuse
at 943 199 1; shot 4                               # refused change
