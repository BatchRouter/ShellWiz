# Record, take over a taken combination, cancel, refuse, and have a write fail.
# SHORTCUTS_DESKTOP=KDE or GNOME shows the page on another desktop.
K=org.cinnamon.desktop.keybindings
free(){ sleep .3; python3 -I $T/kbfree.py "$1"; }
show(){ echo "$1: calculator=$(gsettings get $K.media-keys calculator) tile-left=$(gsettings get $K.wm push-tile-left) tile-right=$(gsettings get $K.wm push-tile-right)"; }
search shortcuts; sleep 1; shot list
if [ -z "$SHORTCUTS_DESKTOP" ]; then
  at 410 115; $XT type calculator sleep .8; at 400 199 .8
  at 300 277 .8; shot recording; python3 -I $T/kbfree.py while-recording
  $XT key Super_L+k sleep 1.2; shot saved; show saved; free saved
  at 300 317 .8; $XT key Super_L+Left sleep 1; shot conflict; show asked; free conflict
  at 345 382 1.5; show moved
  at 300 357 .8; $XT key Escape sleep .8; show escape; free escape
  at 300 357 .8; $XT key a sleep .8; shot letter; show letter; free letter
  at 300 390 .8; $XT key Super_L sleep 1.2; shot lone; show lone-super; free lone-super
  echo calculator > $T/shortcuts.refuse
  at 300 397 .8; $XT key Super_L+Right sleep 1; at 345 462 2; shot refused; show refused; free refused
  : > $T/shortcuts.refuse
fi
