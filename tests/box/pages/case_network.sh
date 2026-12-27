# Coordinates are in the window. $T/network.steps holds the steps to run.
wheel(){ python3 -I $T/scroll.py $((WX+600)) $((WY+400)) $1; }
type_(){ $XT type "$1" sleep .4; }
# The typing tool has no key names for punctuation.
dots(){ local IFS=. first=1 part; for part in $1; do [ $first = 1 ] || "$XT" key period; "$XT" type "$part"; first=0; done; sleep .3; }
search network; sleep 1.5
H=$(xwininfo -name Settings | awk "/Height:/{print \$NF}"); B=$((H-724))
source $T/network.steps
