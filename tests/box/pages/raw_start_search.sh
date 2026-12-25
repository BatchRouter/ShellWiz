# Leaving a folder out of the results and keeping a result at the top, with the
# keys, and the list on the settings page that takes each back.
window_manager
source "$T/raw_start_common.sh"
picture() { "$XT" still 1.5 shot "$T/search-$1.png"; }
mkdir -p "$T/bin" "$HOME/foo/old"
for file in foo/notes-one.txt foo/old/notes-old.txt foobar/notes-two.txt; do
    echo note >"$HOME/$file"
    found+="{\"kind\":\"file\",\"path\":\"$HOME/$file\"},"
done
# A search tool that always finds these three.
printf '#!/bin/sh\ncat <<JSON\n{"results":[%s]}\nJSON\n' "${found%,}" >"$T/bin/srw"
chmod +x "$T/bin/srw"
export PATH=$T/bin:$PATH
desktop
app=$!
open; "$XT" type notes sleep 2; picture 01-all-three
"$XT" key Shift_L+F10 sleep .8; picture 02-menu-of-a-file
"$XT" key Down key Down key Down key Return sleep 2; picture 03-folder-left-out
close
open; "$XT" type easel sleep 1.5 key Shift_L+F10 sleep .8; picture 04-menu-of-an-app
"$XT" key Down key Down key Return sleep 1.5; picture 05-kept
close
open; "$XT" type a sleep 1.5; picture 06-kept-leads
close
echo "rules: $(cat "$XDG_CONFIG_HOME/ShellWiz/search-rules.json")"
kill $app; wait $app 2>/dev/null
desktop
app=$!
open; "$XT" type notes sleep 2; picture 07-still-left-out
close
"$BIN" --settings privacy; "$XT" sleep 2 still
picture 08-settings
"$XT" click 686 378 sleep 1.5; picture 09-searched-again
echo "rules: $(cat "$XDG_CONFIG_HOME/ShellWiz/search-rules.json")"
kill $app 2>/dev/null
grep -i panic "$T/shell.log"
