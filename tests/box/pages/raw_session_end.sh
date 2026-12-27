# What our own session leaves behind: the colors for GTK and Qt apps are given
# to services at the start and taken back at the end. Says OK or WRONG.
size
windows=$S/../../window-manager/target/debug/wiz-windows
data=$XDG_DATA_HOME/shellwiz/qt
printf '#!/bin/sh\nunset LD_LIBRARY_PATH\n[ "$1" = --signed-out ] && exec "%s" "$1"\nsleep 2\n' "$BIN" >"$T/shell"
chmod +x "$T/shell"
dbus-monitor --session "member='UpdateActivationEnvironment'" >"$T/told.log" 2>&1 &
sleep .5
env GTK_THEME=ShellWiz QT_QPA_PLATFORMTHEME=kde KDE_SESSION_VERSION=5 "XDG_CONFIG_DIRS=$data:/etc/xdg" \
    LD_LIBRARY_PATH="$LABWC_ROOT/usr/lib/$(uname -m)-linux-gnu" "$windows" --window "$SIZE" --after --signed-out -- "$T/shell" --session >"$T/windows.log" 2>&1
sleep .5
python3 -I - "$T/told.log" "$data" <<'PY'
import re, sys
calls = open(sys.argv[1]).read().split("member=UpdateActivationEnvironment")[1:]
calls = [dict(re.findall(r'string "([^"]*)"\s+string "([^"]*)"', call)) for call in calls]
given = {"GTK_THEME": "ShellWiz", "QT_QPA_PLATFORMTHEME": "kde", "KDE_SESSION_VERSION": "5", "XDG_CONFIG_DIRS": sys.argv[2] + ":/etc/xdg"}
back = {"GTK_THEME": "", "QT_QPA_PLATFORMTHEME": "", "KDE_SESSION_VERSION": "", "XDG_CONFIG_DIRS": "/etc/xdg"}
for name, wanted, call in (("start", given, calls[:1]), ("end", back, calls[-1:])):
    seen = {key: call[0].get(key) for key in wanted} if len(calls) == 2 else calls
    print("OK" if seen == wanted else "WRONG", name, seen)
PY
cat "$T/windows.log"
