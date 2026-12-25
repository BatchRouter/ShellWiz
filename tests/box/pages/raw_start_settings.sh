# The launcher keeps its own size, and the settings page of Start with its sizes
# and the switch for recent apps and files.
window_manager
source "$T/raw_start_common.sh"
picture() { "$XT" still shot "$T/sizes-$1.png"; }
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
"$XT" move 1000 500 sleep .3 scroll down 8 sleep 1; picture 13-settings
"$XT" scroll down 8 sleep 1; picture 14-settings-further
kill $app 2>/dev/null
grep -i panic "$T/shell.log"
