# Search with apps, nothing found, and a sum.
window_manager
picture() { "$XT" move 1100 200 still shot "$T/search-$1.png"; }
desktop
"$XT" click 514 875 sleep .4 type calc sleep .3; picture 1
"$XT" key Escape sleep .2 key Escape sleep .3 click 514 875 sleep .3 type zzqx sleep .3; picture 2
"$XT" key Escape sleep .2 key Escape sleep .3 click 514 875 sleep .3 type "15% of 80" sleep .3; picture 3
grep -i panic "$T/shell.log"
