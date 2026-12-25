# Folders of pinned apps: made by dropping, moved as before, opened, named, an
# app pulled out, all of it again with the keys alone, and after a restart.
window_manager
source "$T/raw_start_common.sh"
picture() { "$XT" still 1.5 shot "$T/folders-$1.png"; }
away() { "$XT" move 1430 300 sleep .3; }
# The middle of the first pinned tiles.
one=482 two=575 three=668 row=388
desktop
app=$!
open; away; picture 01-pins
# The third onto the middle of the first: the mark while it is held.
"$XT" move $three $row sleep .3 press sleep .2 move $((three - 40)) $row sleep .3 move $one $row sleep .5
picture 02-will-group
"$XT" move $((one - 35)) $row sleep .5; picture 03-will-move
"$XT" move $one $row sleep .3 release sleep .8; away; picture 04-folder
"$XT" click $one $row sleep .8; away; picture 05-open
# Its name.
"$XT" click 640 324 sleep .3 key Control_L+a type "Work" sleep .5 key Return sleep .5; picture 06-named
# The second app of the folder, pulled far down.
"$XT" drag $two 388 700 700 sleep .8; away; picture 07-pulled-out-and-dissolved
kill $app; wait $app 2>/dev/null

# With the keys alone: the first pin, its menu, into a new folder.
desktop
app=$!
open; "$XT" key Down sleep .3 key Shift_L+F10 sleep .8; picture 08-menu-of-a-pin
"$XT" key Down key Return sleep .8; picture 09-choose
"$XT" key Return sleep 1; picture 10-new-folder
# Once more, into the folder that is there.
"$XT" key Down sleep .2 key Down sleep .3 key Shift_L+F10 sleep .6 key Down key Return sleep .6
picture 11-choose-existing
"$XT" key Return sleep 1; picture 12-three-in-it
"$XT" key Down sleep .3 key Return sleep .8; picture 13-open-by-enter
"$XT" key Down sleep .2 key Shift_L+F10 sleep .6; picture 14-menu-in-folder
"$XT" key Down key Down key Return sleep 1; picture 15-taken-out
"$XT" key Down sleep .3 key Return sleep .8 key Escape sleep .8; picture 16-escape-closes-folder
close
kill $app; wait $app 2>/dev/null
desktop
app=$!
open; away; picture 17-after-restart
close
echo "saved: $(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("folders"))' "$saved")"
# An app of the folder is uninstalled.
rm "$XDG_DATA_HOME/applications/atlas.desktop"
kill $app; wait $app 2>/dev/null
desktop
app=$!
open; away; picture 18-uninstalled
kill $app 2>/dev/null
grep -i panic "$T/shell.log"
