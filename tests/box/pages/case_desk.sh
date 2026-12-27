for i in 1 2 3 4 5 6 7 8 9; do xprop -name "ShellWiz Desktop" _NET_WM_OPAQUE_REGION | grep -q = && break; sleep .4; done; sleep 1
G=$(xwininfo -name Settings | awk '/Absolute upper-left X/{x=$4}/Absolute upper-left Y/{y=$4}/Width/{w=$2}END{print x+w-27, y+26}')
$XT click $G sleep 1 rclick 1000 160 sleep .5 click 1060 452 sleep 2.5 shot $T/desk-3.png
$XT move 900 500; for i in 1 2 3; do $XT move 900 50$i; python3 -I $T/scroll.py 900 500 12; done; sleep 1; $XT shot $T/desk-4.png
