# The three sizes of Start: normal, compact and full screen, with the keys and
# the pointer, and the settings page where they are chosen.
window_manager
source "$T/raw_start_common.sh"
picture() { "$XT" still 1.5 shot "$T/sizes-$1.png"; }
away() { "$XT" move 1430 300 sleep .3; }
with() {
    [ -n "${app-}" ] && { kill $app; wait $app 2>/dev/null; }
    sed -i 's/^{"appearance":{[^}]*},/{/' "$saved"
    sed -i "s/^{/{\"appearance\":{$1},/" "$saved"
    desktop
    app=$!
}
with '"start_size":"Normal"'
open; away; picture 1-normal; close
with '"start_size":"Compact"'
open; away; picture 2-compact
"$XT" type chart sleep 1; picture 3-compact-search; close
with '"start_size":"Full"'
open; away; picture 4-full
"$XT" key Down key Down sleep .5; picture 5-full-keys
"$XT" key Shift_L+F10 sleep .8; picture 6-full-menu
"$XT" key Escape sleep .6 key Escape sleep .8; picture 7-full-closed-by-escape
open; "$XT" click 100 400 sleep .8; picture 8-full-closed-beside
open; "$XT" click 720 80 sleep .5; away; picture 9-full-stays-on-a-click-inside
"$XT" type chart sleep 1; picture 10-full-search
close
with '"start_size":"Full","animation_time":0'
"$XT" key Super_L sleep .2; picture 11-full-without-animation
close
kill $app 2>/dev/null
grep -i panic "$T/shell.log"
