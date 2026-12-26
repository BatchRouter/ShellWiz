# Uninstalling an app from search, which leads to the question on its page, and
# Ctrl+Shift+Esc for the task manager. The apps are made up.
export PATH=$T/fakes:$PATH
apps=$XDG_DATA_HOME/applications
mkdir -p "$T/fakes" "$apps"
: >"$CALLS"
printf '#!/bin/sh\necho "made-up $*" >>"$CALLS"\n' >"$T/fakes/made-up"
chmod +x "$T/fakes/made-up"
for name in TaskWiz "Testing One" "Testing Two"; do
    printf '[Desktop Entry]\nType=Application\nName=%s\nExec=made-up %s\n' "$name" "${name#* }" >"$apps/${name// /-}.desktop"
done
window_manager
desktop
picture() { "$XT" move 1430 300 still shot "$T/uninstall-$1.png"; }
"$XT" key Control_L+Shift_L+Escape sleep 1.5
grep -qx "made-up TaskWiz" "$CALLS" && echo "OK: the keys open the task manager" || echo "NOT OK: the keys: $(cat "$CALLS")"
"$XT" key Super_L sleep .8 type "testing one" sleep 1 key Right sleep .8; picture 1-actions
"$XT" key Down key Down key Down key Down key Down key Return sleep .7; picture 2-soon
sleep 1.5; picture 3-question
[ -f "$apps/Testing-One.desktop" ] && echo "OK: nothing is gone before the answer" || echo "NOT OK: it is gone already"
"$XT" click 576 657 sleep 2.5; picture 4-gone
[ -f "$apps/Testing-One.desktop" ] && echo "NOT OK: it is still there" || echo "OK: it is gone"
[ -f "$apps/Testing-Two.desktop" ] && echo "OK: the other one stays" || echo "NOT OK: the other one is gone too"
