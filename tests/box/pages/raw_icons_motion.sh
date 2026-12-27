# Icons ease to their place after a drop and the selection box fades, with and
# without animations, and with a hundred icons. Nothing changes afterwards.
window_manager
mkdir -p "$HOME/Desktop" "$XDG_CONFIG_HOME"
echo a >"$HOME/Desktop/a.txt"
tools=$(dirname "$XT")
film() { "$tools/film.py" "$T/motion-$1.png" "$2" "${@:3}" & filming=$!; sleep .3; }
drop() { "$XT" move "$1" "$2" sleep .2 press sleep .2 move $(($1 + 60)) "$2" sleep .2 move "$3" "$4" sleep .5; }
desktop
for how in on off; do
    drop 64 255 478 316
    film drop-$how 1.2 390 180 210 210; "$XT" release; wait $filming
    "$XT" still shot "$T/motion-dropped-$how.png"
    "$XT" move 800 200 press sleep .2 move 1000 420 sleep .5
    film box-$how 1.2 780 180 240 260; "$XT" release; wait $filming
    film rest-$how 1.5 0 0 720 500; wait $filming
    drop 489 272 64 255
    "$XT" release still
    gsettings set org.cinnamon.desktop.interface enable-animations false; "$XT" sleep 2
done
gsettings set org.cinnamon.desktop.interface enable-animations true
python3 -c 'import sys,pathlib; [pathlib.Path(sys.argv[1], f"file {n:03}.txt").write_text("x") for n in range(100)]' "$HOME/Desktop"
"$XT" sleep 3 still click 800 200 sleep .5 key Control_L+a sleep .5
shot=$T/motion-hundred
"$XT" shot "$shot.png"
drop 64 255 540 300
"$XT" shot "$shot-dragged.png"
film hundred 1.5 0 0 960 600; "$XT" release; wait $filming
"$XT" still shot "$shot-after.png"
film hundred-rest 1.5 0 0 720 500; wait $filming
grep -i panic "$T/shell.log"
