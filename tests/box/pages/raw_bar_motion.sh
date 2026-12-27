# Films: ten apps that open and close quickly, one that opens, and a press.
window_manager
desktop
tools=$(dirname "$XT")
film() { "$tools/film.py" "$T/bar_motion-$1.png" "${@:2}" & sleep .2; }
film come 1.4 300 852 840 46; "$tools/windows.py" 10 .1 1.2 & sleep 2.2; "$XT" shot "$T/bar_motion-1.png"
film go 1.4 300 852 840 46; "$XT" sleep 1.6 still; "$XT" shot "$T/bar_motion-2.png"
film press .6 660 852 100 46; "$XT" move 690 873 sleep .1 press sleep .2 release sleep .4
grep -i panic "$T/shell.log"
