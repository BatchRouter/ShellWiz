# Other apps ask for a file window through the real desktop portal of this
# computer. Run with LIMIT=420. STEP=apps runs only the programs of others.
window_manager
export PATH=$T/bin:$PATH
mkdir -p "$HOME/files/sub" "$HOME/Documents" "$XDG_CONFIG_HOME/xdg-desktop-portal"
for name in a.txt c.txt b.png d.jpg; do echo "$name" >"$HOME/files/$name"; done
conf=$XDG_CONFIG_HOME/xdg-desktop-portal/x-cinnamon-portals.conf
# A choice of the person that has to stay.
printf '[preferred]\ndefault=xapp;gtk;\norg.freedesktop.impl.portal.Screenshot=xapp;\n' >"$conf"
cp "$conf" "$T/before.conf"

# A session bus that starts services, also those in the home folder.
cat >"$T/session.conf" <<'CONF'
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>
<standard_session_servicedirs/>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
CONF
DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --config-file="$T/session.conf" --print-address --fork 2>"$T/bus.log")
export DBUS_SESSION_BUS_ADDRESS

# The portal of this computer reads the file that describes a window only from
# the system's folders. The box stands in for an installed package: the system's
# files and ours, in a folder that the portal and the taskbar are pointed at.
portals=$T/system/xdg-desktop-portal/portals
mkdir -p "$portals"
ln -s /usr/share/xdg-desktop-portal/portals/* "$portals/"
cp "$S/../../packaging/linux/wiz.portal" "$portals/"
# With this folder set, the portal reads the choice from it too.
ln -s "$conf" "$portals/x-cinnamon-portals.conf"
export XDG_DATA_DIRS=$T/system:/usr/local/share:/usr/share
portal() {
    XDG_DESKTOP_PORTAL_DIR=$portals /usr/libexec/xdg-desktop-portal -v -r >>"$T/portal.log" 2>&1 &
    portal_pid=$!
    sleep 2.5
}
# up TITLE: waits for a window and says where it is and what it belongs to.
up() {
    for _ in $(seq 100); do xwininfo -name "$1" >/dev/null 2>&1 && break; sleep .2; done
    xwininfo -name "$1" >/dev/null 2>&1 || { echo "NO WINDOW: $1"; return 1; }
    "$XT" sleep 1.2 still
    eval "$(xwininfo -name "$1" | awk '/Absolute upper-left X/{print "X="$NF} /Absolute upper-left Y/{print "Y="$NF} /Width:/{print "W="$NF} /Height:/{print "H="$NF}')"
    echo "window: $1 at $X,$Y ${W}x$H, $(xprop -name "$1" WM_TRANSIENT_FOR)"
}
gone() {
    for _ in $(seq 40); do xwininfo -name "$1" >/dev/null 2>&1 || return 0; sleep .2; done
    echo "STILL THERE: $1"
}
ask() { python3 -I "$T/choose_ask.py" "$1" >"$T/ask-$1.txt" 2>&1 & asker=$!; }
said() { wait "$asker" 2>/dev/null; cat "$T/ask-$1.txt"; }
picture() { "$XT" still shot "$T/$PAGE-$1.png"; }
ours() { pgrep -fc -- "--open-save" || true; }

taskbar() {
    "$BIN" >>"$T/shell.log" 2>&1 &
    bar=$!
    sleep 3
}
# The switch, on the page of default apps.
switch() {
    "$BIN" --settings apps
    up Settings
    "$XT" move $((X + 600)) $((Y + 400)) wheel 3 sleep 1 still
    picture "switch-before-$1"
    "$XT" click $((X + SX)) $((Y + SY)) sleep 2 still
    picture "switch-after-$1"
    "$XT" click $((X + 972)) $((Y + 26)) sleep 1
}
SX=948 SY=564
taskbar

if [ "${STEP:-}" = look ]; then
    "$BIN" --settings apps
    up Settings
    "$XT" move $((X + 600)) $((Y + 400)) wheel 3 sleep 1 still
    picture page
    return
fi

portal
switch on
echo "--- the configuration while on"; cat "$conf"
ls "$XDG_DATA_HOME/xdg-desktop-portal/portals" "$XDG_DATA_HOME/dbus-1/services"
echo "--- the portal of before the switch still shows the old window"
ask old
up "The window from before" && picture old-still
"$XT" key Escape sleep 1
said old
kill $portal_pid; wait $portal_pid 2>/dev/null
echo "--- after the portal started again"
portal

if [ "${STEP:-}" != apps ]; then
    ask open; up "Open one" && picture open && "$XT" key Down key Down sleep .3 key Return
    said open
    ask several; up "Open several" && "$XT" key Down key Down sleep .2 down Shift_L key Down up Shift_L sleep .5 && picture several && "$XT" key Return
    said several
    ask folder; up "Choose a folder" && picture folder && "$XT" key Return
    said folder
    ask save; up "Save the page" && picture save && "$XT" type "a/b" key Return sleep 1 && picture slash &&
        "$XT" down Control_L key a up Control_L type "mine.html" key Return
    said save
    ask over; up "Save over" && "$XT" key Return sleep 1.5 && picture over &&
        "$XT" key Escape sleep 1 && picture over-kept && "$XT" key Return sleep 1.5 &&
        "$XT" click $((X + W / 2 + 140)) $((Y + H / 2 + 45))
    said over
    ask into; up "Save two" && picture into && "$XT" key Return sleep 1.5 && picture into-ask &&
        "$XT" key Escape sleep .8 key Return sleep 1.5 click $((X + W / 2 + 140)) $((Y + H / 2 + 45))
    said into
    ask cancel; up "Give up" && "$XT" key Escape
    said cancel
    ask close; up "Closed from outside"; said close; gone "Closed from outside"
    ask away; up "The app goes away"; said away; gone "The app goes away"
    ask filter; up "Only pictures" && picture filter && "$XT" key Down key Down sleep .3 key Return
    said filter
    ask choices; up "Two lines gnp.exe" && picture choices && "$XT" key Down key Down sleep .3 key Return
    said choices
    echo "windows left: $(ours)"

    echo "--- two apps at the same time"
    ask open; first=$asker; up "Open one"
    ask cancel; up "Give up"
    echo "windows: $(ours)"; picture two
    "$XT" key Escape sleep 1
    said cancel
    echo "windows: $(ours)"
    "$XT" sleep .5 key Escape
    asker=$first; said open

    echo "--- the taskbar ends while a window is open"
    ask open; up "Open one"
    kill $bar; wait $bar 2>/dev/null
    said open
    gone "Open one"
    echo "windows left: $(ours)"
    echo "--- without a taskbar apps get the window from before"
    ask old
    up "The window from before" && picture without-taskbar && "$XT" key Escape
    said old
    echo "--- the taskbar is back"
    taskbar
    ask open; up "Open one" && picture back && "$XT" key Escape
    said open
fi

echo "--- a GTK program"
printf 'text of a\n' >"$HOME/Documents/note.txt"
if command -v drawing >/dev/null; then
    GTK_USE_PORTAL=1 drawing >"$T/drawing.log" 2>&1 &
    other=$!
    sleep 5
    # It asks once whether to show its manual.
    "$XT" key Escape sleep 1 down Control_L key o up Control_L sleep 4 still
    picture drawing
    echo "windows: $(ours)"
    "$XT" key Escape sleep 1
    kill $other; wait $other 2>/dev/null
fi
echo "--- a GTK program that prints what it was given"
GTK_USE_PORTAL=1 zenity --file-selection --title "For zenity" --filename "$HOME/Documents/" >"$T/zenity.txt" 2>"$T/zenity.log" &
other=$!
up "For zenity" && picture zenity && "$XT" key Down sleep .3 key Return
wait $other
echo "it got: $(cat "$T/zenity.txt")"
echo "--- the text editor of this desktop"
GTK_USE_PORTAL=1 xed >"$T/xed.log" 2>&1 &
other=$!
sleep 4
"$XT" still down Control_L key o up Control_L sleep 4 still
picture xed
echo "windows: $(ours)"
"$XT" key Escape sleep 1
kill $other; wait $other 2>/dev/null

echo "--- a browser saves a page"
mkdir -p "$T/profile"
cat >"$T/profile/user.js" <<'PREFS'
user_pref("widget.use-xdg-desktop-portal.file-picker", 1);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("datareporting.policy.dataSubmissionPolicyBypassNotification", true);
user_pref("trailhead.firstrun.didSeeAboutWelcome", true);
PREFS
printf '<title>A page</title><h1>A page to save</h1>\n' >"$HOME/files/shown.html"
MOZ_DISABLE_CONTENT_SANDBOX=1 firefox --no-remote --profile "$T/profile" "file://$HOME/files/shown.html" >"$T/firefox.log" 2>&1 &
other=$!
sleep 12
"$XT" still down Control_L key s up Control_L sleep 5 still
picture firefox
echo "windows: $(ours)"
"$XT" type "kept" key Return sleep 3
ls "$HOME"/*/kept* "$HOME"/kept* 2>/dev/null
kill $other; wait $other 2>/dev/null

echo "--- off again"
switch off
diff "$T/before.conf" "$conf" && echo "the configuration is as before"
ls "$XDG_DATA_HOME/xdg-desktop-portal/portals" "$XDG_DATA_HOME/dbus-1/services"
kill $portal_pid $bar 2>/dev/null
grep -i panic "$T/shell.log"
