# Data used on the Network page: what was counted, off, a file that cannot be
# removed, and on again.
data=$XDG_CONFIG_HOME/ShellWiz/data-used.json
wheel() { python3 -I "$T/scroll.py" $((WX + 600)) $((WY + 400)) $1; sleep 1; }
search network; sleep 2; wheel 60; shot normal
echo "counted: $(ls "$data" 2>/dev/null)"
at 944 324 2; wheel 60; shot off
echo "after off: $(ls "$data" 2>/dev/null)"
# On again, and then a file that cannot be removed.
at 944 588 2; wheel 60; shot on-again
rm -f "$data"; mkdir -p "$data/held"
at 944 562 2; wheel 60; shot refused
