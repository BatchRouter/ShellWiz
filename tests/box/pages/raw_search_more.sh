# What search does besides finding: what was chosen comes first, actions on a
# result, a command, light and dark, the Trash and ending a program. All apps,
# programs and trashed files are made up. Run with LIMIT=150.
export PATH=$T/fakes:$PATH
mkdir -p "$T/fakes" "$XDG_DATA_HOME/applications" "$XDG_DATA_HOME/Trash/files"
: >"$CALLS"
for name in One Two; do
    printf '[Desktop Entry]\nType=Application\nName=Testing %s\nExec=made-up %s\n' $name $name \
        >"$XDG_DATA_HOME/applications/testing-$name.desktop"
done
printf '#!/bin/sh\necho "made-up $*" >>"$CALLS"\n' >"$T/fakes/made-up"
printf '#!/bin/sh\necho "terminal $*" >>"$CALLS"\n' >"$T/fakes/made-up-terminal"
# Only the made-up Trash is ever emptied.
cat >"$T/fakes/gio" <<'END'
#!/bin/sh
[ "$1 $2" = "trash --empty" ] || exec /usr/bin/gio "$@"
echo "gio $*" >>"$CALLS"
rm -f "$XDG_DATA_HOME"/Trash/files/*
END
chmod +x "$T"/fakes/*
touch "$XDG_DATA_HOME/Trash/files/a" "$XDG_DATA_HOME/Trash/files/b" "$XDG_DATA_HOME/Trash/files/c"
gsettings set org.cinnamon.desktop.default-applications.terminal exec made-up-terminal
window_manager
# MIDDLE=1 tries the same with the launcher in the middle and without animations.
if [ -n "${MIDDLE:-}" ]; then
    mkdir -p "$XDG_CONFIG_HOME/ShellWiz"
    echo '{"appearance":{"launcher":"Middle"}}' >"$XDG_CONFIG_HOME/ShellWiz/desktop.json"
    gsettings set org.cinnamon.desktop.interface enable-animations false
fi
# A program that runs on until it is asked to end, and one that does not listen.
cp "$(command -v sleep)" "$T/fakes/chatterbox"
chatterbox 300 &
bash -c 'trap "" TERM; exec -a stubborn "$0" 300' "$T/fakes/chatterbox" &
picture() { "$XT" move 1430 300 still shot "$T/more-$1.png"; }
desktop
app=$!
open() { "$XT" key Super_L sleep .8 type "$1" sleep 1; }
close() { "$XT" key Escape sleep .3 key Escape sleep .6; }

open testing; picture 01-before
"$XT" key Down key Return sleep 1.5
open testing; picture 02-learned
"$XT" key Right sleep .8; picture 03-actions
"$XT" key Escape sleep .8; picture 04-escape-back
"$XT" key Shift_L+F10 sleep .8; picture 04a-shift-f10
"$XT" key Escape sleep .8
# The first result, with the other button.
"$XT" rclick 600 397 sleep .8; picture 04b-right-click
"$XT" key Escape sleep .5
close

open "> made-up 'two words' \$HOME"; picture 05-command
"$XT" key Return sleep 1.2
open "> made-up in"; "$XT" key Down key Return sleep 1.2
open "> nothing-like-this"; "$XT" key Return sleep 1.2; picture 06-missing
close

open light; picture 07-light
"$XT" key Return sleep 1.2
echo "look: $(tr '\n' ' ' <"$XDG_CONFIG_HOME/shellwiz/look.txt" 2>/dev/null)"
open dark; picture 07a-dark
"$XT" key Return sleep 1.2
echo "look: $(tr '\n' ' ' <"$XDG_CONFIG_HOME/shellwiz/look.txt" 2>/dev/null)"
echo "scheme: $(gsettings get org.x.apps.portal color-scheme 2>/dev/null) $(gsettings get org.gnome.desktop.interface color-scheme)"

open "empty trash"; picture 08-trash
"$XT" key Return sleep .8; picture 09-trash-question
"$XT" key Return sleep .5; echo "after Enter alone: $(ls "$XDG_DATA_HOME/Trash/files" | wc -l)"
"$XT" key Down key Return sleep 1.5; echo "after the choice: $(ls "$XDG_DATA_HOME/Trash/files" | wc -l)"

open "kill chatter"; picture 10-kill
"$XT" key Return sleep .8; picture 11-kill-question
"$XT" key Return sleep .5; echo "after Enter alone: $(pgrep -c -f 'chatterbox|stubborn')"
"$XT" key Down key Return sleep 1.5; echo "after asking the first: $(pgrep -c -f 'chatterbox|stubborn')"
open "kill chatter"; "$XT" key Return sleep .8 key Down key Return sleep 4.5; picture 12-still-running
"$XT" key Down key Return sleep 1.5; echo "after ending: $(pgrep -c -f 'chatterbox|stubborn')"
open "kill shellwiz"; picture 13-kill-shell
close

# Two programs with one name are two. A click elsewhere closes the menu, and
# the question is gone when it opens again.
chatterbox 301 &
chatterbox 302 &
open "kill chatter"; picture 13a-two-of-one-name
"$XT" key Down key Return sleep .8 click 1430 300 sleep 1 key Super_L sleep 1; picture 13b-no-old-question
close
echo "still there: $(pgrep -c -f 'chatterbox 30[12]')"
pkill -f 'chatterbox 30[12]'

"$BIN" --settings privacy; "$XT" sleep 3 still; picture 14-privacy
counted=$XDG_CONFIG_HOME/ShellWiz/search-learned.json
echo "counted: $(cat "$counted")"
# The switch, at its place in the picture before.
"$XT" click 1163 211 sleep 1.5 still; picture 15-switched-off
echo "file after switching off: $(ls "$counted" 2>/dev/null || echo gone)"
kill $app 2>/dev/null
echo "calls:"; cat "$CALLS"
grep -i panic "$T/shell.log"
