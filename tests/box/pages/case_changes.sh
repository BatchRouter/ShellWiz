search changes; sleep 2; shot 1
# Save, then change two things elsewhere and load the file again.
at 312 222 1.5; shot 2
gsettings set org.cinnamon.desktop.wm.preferences num-workspaces 4
gsettings set org.cinnamon.settings-daemon.plugins.color night-light-enabled false
search home; search changes; sleep 2
at 462 222 2; shot 3
at 315 159 3; shot 4
# Undo brings the values from before the load back.
at 642 222 2; shot 5
at 315 159 3; echo "after undo: $(gsettings get org.cinnamon.desktop.wm.preferences num-workspaces)"
# A file from somebody else: what cannot be used is named, and nothing else.
cat >$T/settings.json <<'END'
{"version":1,"options":{"bar_size":"Huge","second_zone":"../../etc/passwd"},
 "system":[{"row":"org.example run","value":"rm -rf"}]}
END
at 462 222 2; shot 6
at 300 182 1
echo '{"version":2}' >$T/settings.json; at 462 222 2; shot 7
# Show opens the page at the row.
at 820 545 .7; "$XT" shot "$T/$PAGE-mark.png"; shot 8
search changes; sleep 2; at 912 370 2; shot 9
echo "after set back: $(python3 -I -c 'import json,sys;print(json.load(open(sys.argv[1]))["appearance"]["left"])' $XDG_CONFIG_HOME/ShellWiz/desktop.json)"
at 305 325 1; shot 10
at 315 355 3; shot 11
gsettings get org.cinnamon.desktop.wm.preferences num-workspaces
gsettings get org.cinnamon.desktop.interface text-scaling-factor
