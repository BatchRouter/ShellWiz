# Every panel of the taskbar, one after the other.
window_manager
picture() { "$XT" move 700 200 still shot "$T/panels-$1.png"; }
desktop
number=0
for spot in 1194 1228 1258 1286 1384 1406; do
    number=$((number + 1))
    "$XT" click $spot 875 sleep .4; picture $number
    "$XT" key Escape sleep .3
done
"$XT" rclick 900 875 sleep .4; picture 7
"$XT" key Escape sleep .3 rclick 700 875 sleep .4; picture 8
grep -i panic "$T/shell.log"
