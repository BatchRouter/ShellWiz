# The Power menu of Start with the pointer and with keys, and quick settings with keys alone.
window_manager
export PATH=$T/bin:$PATH
: >"$CALLS"
PAGE=quick python3 -I "$T/mock_base.py" "$CALLS" >"$T/power_menu.mock" 2>&1 &
for _ in $(seq 50); do grep -q ready "$CALLS" && break; sleep .1; done
source "$T/a11y.sh"
desktop
picture() { "$XT" still 3 shot "$T/power-menu-$1.png"; }
walk() { "$S/access.py" walk "$T" "$1" >>"$T/keys.txt" 2>>"$T/access.err"; }
"$BIN" --do quick; sleep 2; picture 1-quick
walk quick
"$XT" key Escape sleep .8
"$BIN" --do power; sleep 1.5; picture 2-open
walk power-menu
"$XT" key Tab key Tab sleep .4; picture 3-keys
"$XT" key Escape sleep .5; picture 4-closed
grep -i panic "$T/shell.log"
