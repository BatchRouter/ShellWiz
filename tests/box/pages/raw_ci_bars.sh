# The bars of our windows and of made-up windows of other apps, measured in the
# pictures. Part of screens.sh.
gsettings set org.cinnamon.desktop.wm.preferences button-layout ':minimize,maximize,close'
# Our theme for the other apps is saved when the program starts.
"$BIN" >"$T/shell.log" 2>&1 &
shell=$!
for _ in $(seq 100); do
    [[ $(gsettings get org.cinnamon.desktop.interface gtk-theme) == *Wiz* ]] && break
    sleep .2
done
kill $shell
wait $shell 2>/dev/null
# Gives GTK apps the theme. Systems keep it in different places.
for xsettings in /usr/libexec/csd-xsettings /usr/lib/*/cinnamon-settings-daemon/csd-xsettings; do
    [ -x "$xsettings" ] && break
done
"$xsettings" >"$T/xsettings.log" 2>&1 &
sleep 1.5
window_manager --replace
open() { python3 -I "$S/plain.py" "$@" 2>"$T/plain.log" & }
open "Notes" 40 40 640 200
open "A dark window" 40 330 640 200 dark
open "Own bar" 740 40 640 200 bar
desktop
"$BIN" --settings about
"$XT" sleep 1 still
"$BIN" --files "$HOME" >"$T/files.log" 2>&1 &
"$XT" sleep 2 still
"$S/screens.py" bars Settings FileWiz "Notes" "A dark window" "Own bar"
grep -i panic "$T/shell.log"
