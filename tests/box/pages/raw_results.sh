# The results of the search before, while and after one more letter, the same
# with animations off, and the options of the taskbar in Settings.
window_manager
tools=$(dirname "$XT")
desktop
open() { "$XT" click 514 875 sleep .5 type "$1" sleep .8; }
close() { "$XT" key Escape sleep .3 key Escape sleep .5; }
picture() { "$XT" still shot "$T/results-$1.png"; }
typed() {
    open s; "$XT" key Down key Down key Down key Down key Down key Down sleep .5; picture "$1-before"
    "$tools/film.py" "$T/results-$1-film.png" 1.2 300 250 840 600 & sleep .2
    "$XT" type o sleep .06 shot "$T/results-$1-during.png" sleep .8
    wait $!; picture "$1-after"; close
}
typed moving
gsettings set org.cinnamon.desktop.interface enable-animations false; "$XT" sleep 1
typed still
"$BIN" --settings taskbar; "$XT" sleep 1.5 still; picture settings
grep -i panic "$T/shell.log"
