scroll(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
if [ "$STEP" = b ]; then search apps; sleep 1.6; scroll 40; sleep .3; at 947 515 1.5; shot 5; at 330 560 .5; shot 6; at 330 590 2.5; shot 7; return; fi
search apps; sleep 1.6; at 860 252 .5; at 830 330 .8; scroll 8; sleep .3; shot 1; at 947 400 .8; shot 2; ls $XDG_CONFIG_HOME/autostart 2>/dev/null; cat $XDG_CONFIG_HOME/mimeapps.list 2>/dev/null
