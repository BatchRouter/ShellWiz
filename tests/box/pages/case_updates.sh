scroll(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
search updates; sleep 1.5; shot 1
case "$(cat $T/updates.case 2>/dev/null)" in
absent) ;;
options)
  scroll 30; shot 11; at 943 461 1.5; at 943 421 2; at 297 640 1; scroll 6; shot 12; at 364 410; $XT type editor sleep .5; at 537 410 2; shot 13; scroll -40; shot 14; cat $XDG_CONFIG_HOME/glib-2.0/settings/keyfile > $T/updates.keyfile ;;
driver)
  scroll 30; shot 2
  at 921 434 2; scroll 30; shot 7; at 288 363 3; scroll 30; shot 8 ;;
refused)
  at 903 164 1.5; shot 9                      # busy
  rm -f $T/updates.busy; touch $T/updates.refused
  at 297 274 1.5; at 290 371 1.5; shot 10 ;;    # no permission
*)
  at 297 209 1; shot 3                        # more than updates: asks
  at 290 371 2; shot 4                        # install, progress
  at 972 26 1; $BIN --settings; sleep 1; search updates; sleep .5; shot 5   # reopened while running
  sleep 8; shot 6 ;;
esac
