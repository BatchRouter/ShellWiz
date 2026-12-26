# Every place of the desktop, read as a screen reader reads it. One .tree file
# each, and what is missing in them in to_fix.txt. Run with LIMIT=300.
window_manager
export PATH=$T/bin:$PATH
: >"$CALLS"
python3 -I "$T/mock_base.py" "$CALLS" >"$T/access.mock" 2>&1 &
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME/ShellWiz"
echo text >"$HOME/Desktop/Letter.txt"
export SHELLWIZ_ONE_WINDOW=1
source "$T/a11y.sh"
desktop
read_tree() { "$XT" still 3; "$S/access.py" tree >"$T/$1.tree" 2>>"$T/access.err"; }
closed() { "$XT" key Escape sleep .3 key Escape sleep .5; }
read_tree 01-desktop
"$XT" key Super_L sleep 1.2; read_tree 02-start
"$XT" type "se" sleep 1.5; read_tree 03-search
"$XT" key Escape; closed
number=3
for spot in 1194 1228 1258 1286 1384 1406; do
    number=$((number + 1))
    "$XT" click $spot 875 sleep .8; read_tree 0$number-panel
    closed
done
"$XT" rclick 100 500 sleep .8; read_tree 10-desktop-menu
closed
python3 -I "$T/windows.py" >"$T/windows.log" 2>&1 & others=$!
sleep 2.5
"$XT" down Alt_L key Tab sleep 1.2; read_tree 11-switcher
"$XT" up Alt_L sleep .5
"$XT" down Super_L key Tab up Super_L sleep 1.2; read_tree 12-windows
closed
"$BIN" --do clipboard; sleep 1.2; read_tree 13-clips
closed
"$BIN" --do emoji; sleep 1.5; read_tree 14-emoji
closed
kill $others
"$BIN" --settings; sleep 2
# Every page of the list, by its id.
for page in $(sed -n 's/^    id: "\(.*\)",$/\1/p' "$S"/../../src/pages/*.rs); do
    "$BIN" --settings "$page"; sleep 1.4; read_tree "20-$page"
done
"$S/access.py" check "$T" >"$T/to_fix.txt"
tail -1 "$T/to_fix.txt"
grep -i panic "$T/shell.log"
