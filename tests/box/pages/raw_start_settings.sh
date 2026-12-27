# The launcher keeps its own size, and the settings page of Start with its sizes
# and the switch for recent apps and files.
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
with '"start_size":"Full","launcher":"Middle"'
open; away; picture 12-launcher-keeps-its-size; close
with '"start_size":"Normal"'
"$BIN" --settings taskbar; "$XT" sleep 2 still
python3 -I "$T/scroll.py" 1000 500 6; picture 13-settings
python3 -I "$T/scroll.py" 1000 500 6; picture 14-settings-further
python3 -I "$T/scroll.py" 1000 500 6; picture 15-settings-further
kill $app 2>/dev/null
grep -i panic "$T/shell.log"
